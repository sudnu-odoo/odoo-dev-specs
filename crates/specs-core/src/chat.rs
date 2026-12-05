//! One chat turn end to end: record the user message, run the AI CLI in the
//! session folder, stream events, and persist the reply.

use std::path::PathBuf;

use anyhow::Result;
use tokio::sync::oneshot;

use crate::antigravity;
use crate::claude::{self, DiagramTools, TurnSpec};
use crate::events::ChatEvent;
use crate::runner::{run_turn, CliTurn};
use crate::settings::Provider;
use crate::transcript::{TranscriptEntry, TurnRecorder};
use crate::workspace::Workspace;

/// How to run the AI assistant on this machine. The same shared context (source
/// dirs, diagram tools, Odoo runtime, demo data) is used whichever provider answers.
#[derive(Debug, Clone)]
pub struct ClaudeConfig {
    /// The `claude` executable.
    pub program: PathBuf,
    /// Which assistant answers (from the user's settings).
    pub provider: Provider,
    /// Read-only folders for the assistant, e.g. the Odoo source checkouts.
    pub read_dirs: Vec<PathBuf>,
    pub model: Option<String>,
    /// Reasoning effort for the CLI (`low`..`max`); `None` uses its default.
    pub effort: Option<String>,
    /// The `specs-mcp` program giving the assistant diagram tools, when found.
    pub diagram_tools: Option<PathBuf>,
    /// Local Odoo runtime folder, for screenshots of a fresh local Odoo.
    pub runtime_dir: Option<PathBuf>,
    /// Load Odoo demo data into screenshot databases (realistic records).
    pub demo_data: bool,
}

/// The message as the AI gets it: one line on the client's hosting and Odoo version,
/// then the text.
pub fn with_hosting(text: &str, hosting: Option<&str>, version: Option<&str>) -> String {
    let odoo = version.map(|v| format!(", Odoo {v}")).unwrap_or_default();
    let line = match hosting {
        Some("online") => format!(
            "[Hosting: Odoo Online (SaaS){odoo}. No custom Python code; check what is possible first.]"
        ),
        Some("sh") => format!("[Hosting: Odoo.sh{odoo}. Custom modules with Python are possible.]"),
        _ => format!(
            "[Hosting: not chosen yet{odoo}. Ask whether the client is on Odoo Online or Odoo.sh before the feasibility check.]"
        ),
    };
    format!("{line}\n\n{text}")
}

/// The project's context (instructions, files, the client's customizations) goes
/// after the hosting line, with every message, so a change reaches the AI at once.
pub fn with_project(text: &str, context: Option<&str>) -> String {
    match context {
        Some(c) => match text.split_once("\n\n") {
            Some((hosting, rest)) => format!("{hosting}\n{c}\n\n{rest}"),
            None => format!("{c}\n\n{text}"),
        },
        None => text.to_string(),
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
    project: &str,
    session_id: &str,
    text: &str,
    claude: &ClaudeConfig,
    mut on_event: impl FnMut(ChatEvent) + Send,
    cancel: oneshot::Receiver<()>,
) -> Result<ChatEvent> {
    let meta = workspace.session(project, session_id)?;
    let cwd = workspace.session_dir(project, session_id)?;
    // The guides the assistant reads on demand, refreshed when the app is updated.
    claude::guides::install(&cwd)?;
    workspace.append_transcript(
        project,
        session_id,
        &[TranscriptEntry::User { text: text.into() }],
    )?;

    // The AI is told where the client's Odoo runs with every message, so a change
    // of hosting during a session reaches it; the chat keeps only what was typed.
    // The assistant reads the client's linked modules from up-to-date copies.
    if !project.trim().is_empty() {
        let _ = crate::project_context::addons(workspace, project);
        // Screenshots on the project's database, which runs the client's modules.
        if let Some(dir) = &claude.runtime_dir {
            let runtime = odoo_runtime::runtime::Runtime::for_app(
                dir.clone(),
                odoo_runtime::runtime::Tools::default(),
            );
            let _ = crate::project_context::use_project_database(
                workspace, project, session_id, &runtime,
            );
        }
    }
    let text = &with_project(
        &with_hosting(text, meta.hosting.as_deref(), meta.version.as_deref()),
        crate::project_context::prompt(workspace, project).as_deref(),
    );
    let mut read_dirs = claude.read_dirs.clone();
    let mut write_files = vec![];
    if text.contains("[Project context") {
        read_dirs.extend(crate::project_context::dir(workspace, project).ok());
        write_files.extend(crate::project_context::memory_file(workspace, project).ok());
    }
    let spec = TurnSpec {
        session_id: meta.id.clone(),
        resume: meta.started,
        read_dirs,
        write_files,
        model: claude.model.clone(),
        effort: claude.effort.clone(),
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
                    effort: spec.effort.clone(),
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
            // The assistants' failures, said plainly (also in the saved transcript).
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

    workspace.append_transcript(project, session_id, &recorder.finish())?;
    if let Some(id) = conversation_id {
        workspace.set_conversation_id(project, session_id, &id)?;
    }
    if conversation_exists && !meta.started {
        workspace.mark_started(project, session_id)?;
    }
    // run_turn guarantees a Finished; the fallback only guards against a broken invariant.
    Ok(finished.unwrap_or(ChatEvent::Finished {
        is_error: true,
        message: Some("No answer.".into()),
    }))
}

/// How to run the chosen CLI for one turn.
struct Invocation {
    program: PathBuf,
    args: Vec<String>,
    parse: fn(&str) -> Vec<ChatEvent>,
    /// Sent on stdin.
    prompt: String,
}
