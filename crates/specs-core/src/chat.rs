//! One chat turn end to end: record the user message, run the AI CLI in the
//! session folder, stream events, and persist the reply.

use std::path::PathBuf;

use anyhow::Result;
use tokio::sync::oneshot;

use crate::antigravity;
use crate::claude::{self, DiagramTools, TurnSpec};
use crate::events::ChatEvent;
use crate::providers::Provider;
use crate::runner::{run_turn, CliTurn};
use crate::transcript::{TranscriptEntry, TurnRecorder};
use crate::workspace::Hosting;
use crate::workspace::Workspace;

/// How to run the AI assistant on this machine. The same shared context (source
/// dirs, diagram tools, Odoo runtime, demo data) is used whichever provider answers.
#[derive(Debug, Clone)]
pub struct ClaudeConfig {
    pub program: PathBuf,
    pub provider: Provider,
    /// Read-only folders for the assistant, e.g. the Odoo source checkouts.
    pub read_dirs: Vec<PathBuf>,
    pub model: Option<String>,
    /// Reasoning effort for the CLI (`low`..`max`); `None` uses its default.
    pub effort: Option<crate::models::Effort>,
    /// The `specs-mcp` program giving the assistant diagram tools, when found.
    pub diagram_tools: Option<PathBuf>,
    /// Local Odoo runtime folder, for screenshots of a fresh local Odoo.
    pub runtime_dir: Option<PathBuf>,
    /// Load Odoo demo data into screenshot databases (realistic records).
    pub demo_data: bool,
}

/// The message as the AI gets it: one line on the client's hosting and Odoo
/// version, the project's context (instructions, files, the client's
/// customizations) when there is one, then the text as typed. Both are sent with
/// every message, so a change reaches the AI at once.
#[derive(Debug, Clone, Copy, Default)]
pub struct Prompt<'a> {
    pub hosting: Option<Hosting>,
    pub version: Option<&'a str>,
    pub project: Option<&'a str>,
    pub text: &'a str,
}

impl Prompt<'_> {
    pub fn render(&self) -> String {
        let odoo = self
            .version
            .map(|v| format!(", Odoo {v}"))
            .unwrap_or_default();
        let hosting = match self.hosting {
            Some(Hosting::Online) => format!(
                "[Hosting: Odoo Online (SaaS){odoo}. No custom Python code; check what is possible first.]"
            ),
            Some(Hosting::Sh) => format!("[Hosting: Odoo.sh{odoo}. Custom modules with Python are possible.]"),
            None => format!(
                "[Hosting: not chosen yet{odoo}. Ask whether the client is on Odoo Online or Odoo.sh before the feasibility check.]"
            ),
        };
        match self.project {
            Some(context) => format!("{hosting}\n{context}\n\n{}", self.text),
            None => format!("{hosting}\n\n{}", self.text),
        }
    }
}

/// Send `text` in a session and stream the reply to `on_event`.
///
/// The closing [`ChatEvent::Finished`] is *returned* rather than streamed: it is
/// only produced once the transcript and session state are saved, so the caller
/// can release the session before telling the UI the turn is over.
/// Errors only for workspace problems (unknown session, disk errors); AI failures
/// come back as a failed `Finished` and are saved in the transcript.
pub async fn send_message(
    workspace: &Workspace,
    session_id: &str,
    text: &str,
    claude: &ClaudeConfig,
    mut on_event: impl FnMut(ChatEvent) + Send,
    cancel: oneshot::Receiver<()>,
) -> Result<ChatEvent> {
    // Copying the client's modules and querying databases is slow: keep it off the
    // async workers.
    let prepared = {
        let workspace = workspace.clone();
        let (session_id, text) = (session_id.to_string(), text.to_string());
        let runtime_dir = claude.runtime_dir.clone();
        tokio::task::spawn_blocking(move || {
            prepare(&workspace, &session_id, &text, runtime_dir.as_deref())
        })
        .await??
    };
    let Prepared {
        meta,
        cwd,
        project,
        context,
        warnings,
    } = prepared;
    for message in warnings {
        on_event(ChatEvent::Warning { message });
    }
    let text = &Prompt {
        hosting: meta.hosting,
        version: meta.version.as_deref(),
        project: context.as_deref(),
        text,
    }
    .render();
    let mut read_dirs = claude.read_dirs.clone();
    let mut write_files = vec![];
    // Access to the project's folder and memory goes with its context, never
    // with what the message happens to say.
    if context.is_some() {
        read_dirs.push(crate::project_context::dir(workspace, &project)?);
        write_files.push(crate::project_context::memory_file(workspace, &project)?);
    }
    let spec = TurnSpec {
        session_id: meta.id.clone(),
        resume: meta.started,
        read_dirs,
        write_files,
        model: claude.model.clone(),
        effort: claude.effort,
        diagram_tools: claude.diagram_tools.clone().map(|program| DiagramTools {
            program,
            session_dir: cwd.clone(),
            runtime_dir: claude.runtime_dir.clone(),
            demo_data: claude.demo_data,
        }),
    };
    let Invocation {
        program,
        args,
        parse,
        prompt,
    } = match claude.provider {
        Provider::Claude => Invocation {
            program: claude.program.clone(),
            args: claude::args(&spec),
            parse: claude::parse_line,
            prompt: text.into(),
        },
        Provider::Antigravity => {
            if let Some(tools) = &spec.diagram_tools {
                antigravity::write_mcp_config(&cwd, tools)?;
            }
            Invocation {
                program: claude.program.clone(),
                args: antigravity::args(&antigravity::TurnSpec {
                    prompt: text.into(),
                    conversation: meta.conversation_id.clone(),
                    read_dirs: spec.read_dirs.clone(),
                    model: spec.model.clone(),
                    effort: spec.effort,
                    diagram_tools: spec.diagram_tools.is_some(),
                }),
                parse: antigravity::parse_line,
                // The prompt is an argument; nothing is read from stdin.
                prompt: String::new(),
            }
        }
    };
    let turn = CliTurn {
        program,
        args,
        cwd,
        prompt,
    };

    let mut recorder = TurnRecorder::default();
    // The conversation exists once the CLI produced anything, or finished cleanly.
    let mut conversation_exists = false;
    let mut finished = None;
    let mut conversation_id = None;
    run_turn(
        turn,
        parse,
        |event| {
            let event = match event {
                ChatEvent::Finished {
                    is_error: true,
                    message: Some(raw),
                } => ChatEvent::Finished {
                    is_error: true,
                    message: Some(crate::errors::friendly(&raw)),
                },
                other => other,
            };
            conversation_exists |= !matches!(event, ChatEvent::Finished { is_error: true, .. });
            recorder.push(&event);
            if let ChatEvent::Conversation { id } = &event {
                conversation_id = Some(id.clone());
            }
            match event {
                ChatEvent::Finished { .. } => finished = Some(event),
                _ => on_event(event),
            }
        },
        cancel,
    )
    .await;

    workspace.append_transcript(session_id, &recorder.finish())?;
    if let Some(id) = conversation_id {
        workspace.set_conversation_id(session_id, &id)?;
    }
    if conversation_exists && !meta.started {
        workspace.mark_started(session_id)?;
    }
    // run_turn guarantees a Finished; the fallback only guards against a broken invariant.
    Ok(finished.unwrap_or(ChatEvent::Finished {
        is_error: true,
        message: Some("No answer.".into()),
    }))
}

/// What a turn needs from disk before the assistant runs, with the warnings
/// already saved in the transcript.
struct Prepared {
    meta: crate::workspace::SessionMeta,
    cwd: PathBuf,
    project: String,
    context: Option<String>,
    warnings: Vec<String>,
}

/// Record the user message and bring the project context up to date.
fn prepare(
    workspace: &Workspace,
    session_id: &str,
    text: &str,
    runtime_dir: Option<&std::path::Path>,
) -> Result<Prepared> {
    let meta = workspace.session(session_id)?;
    let cwd = workspace.session_dir(session_id)?;
    // Where the session is now, not where the caller last saw it: the project
    // decides which context and memory the AI may read and write.
    let project = workspace.project_of(session_id)?;
    claude::guides::install(&cwd)?;
    workspace.append_transcript(session_id, &[TranscriptEntry::User { text: text.into() }])?;

    // The AI is told where the client's Odoo runs with every message, so a change
    // of hosting during a session reaches it; the chat keeps only what was typed.
    // The assistant reads the client's linked modules from up-to-date copies.
    let mut warnings = Vec::new();
    if !project.trim().is_empty() {
        match crate::project_context::addons(workspace, &project) {
            Ok(addons) => warnings.extend(
                addons
                    .problems
                    .into_iter()
                    .map(|p| format!("The client's modules may be out of date: {p}")),
            ),
            Err(e) => warnings.push(format!("The client's modules could not be updated: {e:#}")),
        }
        if let Some(dir) = runtime_dir {
            let runtime = odoo_runtime::runtime::Runtime::for_app(
                dir.to_path_buf(),
                odoo_runtime::runtime::Tools::default(),
            );
            if let Err(e) = crate::project_context::use_project_database(
                workspace, &project, session_id, &runtime,
            ) {
                warnings.push(format!(
                    "The project's database could not be chosen for this session: {e:#}"
                ));
            }
        }
    }
    let context = match crate::project_context::prompt(workspace, &project) {
        Ok(context) => context,
        Err(e) => {
            warnings.push(format!(
                "The project context could not be read, so this message goes without it: {e:#}"
            ));
            None
        }
    };
    for message in &warnings {
        workspace.append_transcript(
            session_id,
            &[TranscriptEntry::Error {
                message: message.clone(),
            }],
        )?;
    }
    Ok(Prepared {
        meta,
        cwd,
        project,
        context,
        warnings,
    })
}

/// How to run the chosen CLI for one turn.
struct Invocation {
    program: PathBuf,
    args: Vec<String>,
    parse: fn(&str) -> Vec<ChatEvent>,
    /// Sent on stdin.
    prompt: String,
}
