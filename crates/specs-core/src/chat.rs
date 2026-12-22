//! One chat turn end to end: record the user message, run the AI CLI in the
//! session folder, stream events, and persist the reply.

use std::path::PathBuf;

use anyhow::Result;
use tokio::sync::oneshot;

use crate::antigravity;
use crate::assistant::{AssistantConfig, DiagramTools, TurnSpec};
use crate::claude;
use crate::events::ChatEvent;
use crate::providers::Provider;
use crate::runner::{run_turn, CliTurn};
use crate::transcript::{TranscriptEntry, TurnRecorder};
use crate::workspace::{Hosting, SessionMeta, Workspace};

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
    assistant: &AssistantConfig,
    mut on_event: impl FnMut(ChatEvent) + Send,
    cancel: oneshot::Receiver<()>,
) -> Result<ChatEvent> {
    // Copying the client's modules and querying databases is slow: keep it off the
    // async workers.
    let context = {
        let workspace = workspace.clone();
        let (session_id, text) = (session_id.to_string(), text.to_string());
        let assistant = assistant.clone();
        tokio::task::spawn_blocking(move || {
            prepare_context(&workspace, &session_id, &text, &assistant)
        })
        .await??
    };
    for message in &context.warnings {
        on_event(ChatEvent::Warning {
            message: message.clone(),
        });
    }
    let invocation = match build_invocation(workspace, &context, text, assistant) {
        Ok(invocation) => invocation,
        // Kept in the transcript like any failed answer: the message is there already.
        Err(e) => {
            let message = format!("{e:#}");
            workspace.append_transcript(
                session_id,
                &[TranscriptEntry::Error {
                    message: message.clone(),
                }],
            )?;
            return Ok(ChatEvent::Finished {
                is_error: true,
                message: Some(message),
            });
        }
    };
    run_and_record(workspace, &context.meta, invocation, on_event, cancel).await
}

/// What a turn needs from disk before the assistant runs, with the warnings
/// already saved in the transcript.
struct TurnContext {
    meta: SessionMeta,
    cwd: PathBuf,
    project: String,
    /// The project's context for the prompt, when the session has one.
    project_prompt: Option<String>,
    warnings: Vec<String>,
}

/// Record the user message, give a new session its assistant and bring the
/// project context up to date.
fn prepare_context(
    workspace: &Workspace,
    session_id: &str,
    text: &str,
    assistant: &AssistantConfig,
) -> Result<TurnContext> {
    let mut meta = workspace.session(session_id)?;
    // A session belongs to the assistant of its first message.
    if !meta.started && meta.provider != assistant.provider {
        meta = workspace.set_provider(session_id, assistant.provider)?;
    }
    let cwd = workspace.session_dir(session_id)?;
    // Where the session is now, not where the caller last saw it: the project
    // decides which context and memory the AI may read and write.
    let project = workspace.project_of(session_id)?;
    crate::guides::install(&cwd)?;
    workspace.append_transcript(session_id, &[TranscriptEntry::User { text: text.into() }])?;

    // The AI is told where the client's Odoo runs with every message, so a change
    // of hosting during a session reaches it; the chat keeps only what was typed.
    let mut warnings = Vec::new();
    if !project.trim().is_empty() {
        warnings.extend(prepare_project_database(workspace, session_id, assistant));
    }
    let project_prompt = match crate::project_context::prompt(workspace, &project) {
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
    Ok(TurnContext {
        meta,
        cwd,
        project,
        project_prompt,
        warnings,
    })
}

/// How to run the chosen CLI for one turn.
struct Invocation {
    turn: CliTurn,
    parse: fn(&str) -> Vec<ChatEvent>,
}

/// The prompt, the permissions and the command line of the session's assistant.
fn build_invocation(
    workspace: &Workspace,
    context: &TurnContext,
    text: &str,
    assistant: &AssistantConfig,
) -> Result<Invocation> {
    let meta = &context.meta;
    let prompt = Prompt {
        hosting: meta.hosting,
        version: meta.version.as_deref(),
        project: context.project_prompt.as_deref(),
        text,
    }
    .render();
    let mut read_dirs = assistant.read_dirs.clone();
    let mut write_files = vec![];
    // Access to the project's folder and memory goes with its context, never
    // with what the message happens to say.
    if context.project_prompt.is_some() {
        read_dirs.push(crate::project_context::create_dir(
            workspace,
            &context.project,
        )?);
        write_files.push(crate::project_context::memory_file(
            workspace,
            &context.project,
        )?);
    }
    let spec = TurnSpec {
        prompt,
        session_id: meta.id.clone(),
        resume: meta.started,
        conversation_id: meta.conversation_id.clone(),
        read_dirs,
        write_files,
        model: assistant.model.clone(),
        effort: assistant.effort,
        diagram_tools: assistant.diagram_tools.clone().map(|program| DiagramTools {
            program,
            session_dir: context.cwd.clone(),
            runtime_dir: assistant.runtime_dir.clone(),
            demo_data: assistant.demo_data,
        }),
    };
    let (args, parse, stdin): (_, fn(&str) -> Vec<ChatEvent>, _) = match assistant.provider {
        Provider::Claude => (claude::args(&spec), claude::parse_line, spec.prompt),
        Provider::Antigravity => {
            if let Some(tools) = &spec.diagram_tools {
                antigravity::write_mcp_config(&context.cwd, tools)?;
            }
            // The prompt is an argument; nothing is read from stdin.
            (
                antigravity::args(&spec)?,
                antigravity::parse_line,
                String::new(),
            )
        }
    };
    Ok(Invocation {
        turn: CliTurn {
            program: assistant.program.clone(),
            args,
            cwd: context.cwd.clone(),
            prompt: stdin,
        },
        parse,
    })
}

/// Run the CLI, stream its events, and save the transcript and session state.
async fn run_and_record(
    workspace: &Workspace,
    meta: &SessionMeta,
    invocation: Invocation,
    mut on_event: impl FnMut(ChatEvent) + Send,
    cancel: oneshot::Receiver<()>,
) -> Result<ChatEvent> {
    let mut recorder = TurnRecorder::default();
    // The conversation exists once the CLI produced anything, or finished cleanly.
    let mut conversation_exists = false;
    let mut finished = None;
    let mut conversation_id = None;
    run_turn(
        invocation.turn,
        invocation.parse,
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

    workspace.append_transcript(&meta.id, &recorder.finish())?;
    if let Some(id) = conversation_id {
        workspace.set_conversation_id(&meta.id, &id)?;
    }
    if conversation_exists && !meta.started {
        workspace.mark_started(&meta.id)?;
    }
    // run_turn guarantees a Finished; the fallback only guards against a broken invariant.
    Ok(finished.unwrap_or(ChatEvent::Finished {
        is_error: true,
        message: Some("No answer.".into()),
    }))
}

/// Get the chat's project database ready (see
/// [`crate::project_databases::prepare_chat_database`]); returns what the person
/// should be told.
fn prepare_project_database(
    workspace: &Workspace,
    session_id: &str,
    assistant: &AssistantConfig,
) -> Vec<String> {
    let Some(dir) = &assistant.runtime_dir else {
        return Vec::new();
    };
    let runtime = odoo_runtime::runtime::Runtime::for_app(
        dir.clone(),
        odoo_runtime::runtime::Tools::default(),
    );
    let defaults = crate::project_databases::DatabaseDefaults {
        version: assistant.default_version.clone(),
        demo_data: assistant.demo_data,
    };
    match crate::project_databases::prepare_chat_database(
        workspace, session_id, &runtime, &defaults,
    ) {
        Ok(prepared) => prepared
            .problems
            .into_iter()
            .map(|p| format!("The client's modules may be out of date: {p}"))
            .collect(),
        Err(e) => vec![format!(
            "The project's database could not be prepared: {e:#}"
        )],
    }
}
