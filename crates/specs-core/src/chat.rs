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
use crate::workspace::{Access, Hosting, SessionMeta, Workspace};

/// Shortens the conversation so far, keeping a summary (Claude's own command).
pub const COMPACT: &str = "/compact";

/// The message as the AI gets it: one line on the client's hosting and Odoo
/// version, the project's context (instructions, files, the client's
/// customizations) when there is one, then the text as typed. Both are sent with
/// every message, so a change reaches the AI at once.
#[derive(Debug, Clone, Copy, Default)]
pub struct Prompt<'a> {
    pub hosting: Option<Hosting>,
    pub version: Option<&'a str>,
    pub project: Option<&'a str>,
    /// What was said in the session while this AI was away.
    pub handover: Option<&'a str>,
    /// The skills the message asks for with `/id`, see [`crate::skills::requested`].
    pub skills: Option<&'a str>,
    pub access: Access,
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
        let access = match self.access {
            Access::AskFirst => {
                "[Database access: Ask first. Install the apps you need, but describe any record \
you would make or change and ask before doing it.]"
            }
            Access::Auto => {
                "[Database access: Auto. You may make sample records for screens; ask before \
deleting anything or other destructive changes.]"
            }
            Access::ReadOnly => {
                "[Database access: Read only. Never set up or change a database: read screens \
and source only.]"
            }
        };
        let mut head = format!("{hosting}\n{access}");
        if let Some(compare) = compare_line(self.text) {
            head.push('\n');
            head.push_str(&compare);
        }
        if let Some(handover) = self.handover {
            head.push('\n');
            head.push_str(handover);
        }
        if let Some(skills) = self.skills {
            head.push('\n');
            head.push_str(skills);
        }
        match self.project {
            Some(context) => format!("{head}\n{context}\n\n{}", self.text),
            None => format!("{head}\n\n{}", self.text),
        }
    }
}

/// The Odoo versions a message names with `/version-sh-19.0` or
/// `/version-saas-19.3` tokens, as (branch, hosting) in order, once each.
pub fn mentioned_versions(text: &str) -> Vec<(String, Hosting)> {
    let mut found: Vec<(String, Hosting)> = Vec::new();
    for word in text.split_whitespace() {
        let word = word.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let Some(rest) = word.strip_prefix("/version-") else {
            continue;
        };
        let (hosting, number) = if let Some(n) = rest.strip_prefix("sh-") {
            (Hosting::Sh, n)
        } else if let Some(n) = rest.strip_prefix("saas-") {
            (Hosting::Online, n)
        } else {
            continue;
        };
        let branch = match hosting {
            Hosting::Online if !number.ends_with(".0") => format!("saas-{number}"),
            _ => number.to_string(),
        };
        if branch.parse::<odoo_runtime::version::OdooVersion>().is_ok()
            && !found.iter().any(|(b, h)| *b == branch && *h == hosting)
        {
            found.push((branch, hosting));
        }
    }
    found
}

/// The longest handover, in characters; older messages are left out first.
const HANDOVER_LIMIT: usize = 20_000;

/// The messages another AI had in the session, for the AI taking over; `None`
/// when there were none.
fn handover_text(entries: &[TranscriptEntry]) -> Option<String> {
    let mut lines: Vec<String> = entries
        .iter()
        .filter_map(|e| match e {
            TranscriptEntry::User { text } => Some(format!("User: {text}")),
            TranscriptEntry::Assistant { text } => Some(format!("Other AI: {text}")),
            _ => None,
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    let mut total: usize = lines.iter().map(|l| l.len() + 1).sum();
    while total > HANDOVER_LIMIT && lines.len() > 1 {
        total -= lines.remove(0).len() + 1;
    }
    Some(format!(
        "[Handover: before this message the user worked in this session with another AI. \
You have not seen this part; read it and continue from it.]\n{}\n[End of handover]",
        lines.join("\n")
    ))
}

fn compare_line(text: &str) -> Option<String> {
    let versions = mentioned_versions(text);
    if versions.is_empty() {
        return None;
    }
    let named: Vec<String> = versions
        .iter()
        .map(|(branch, hosting)| match hosting {
            Hosting::Sh => format!("{branch} (Odoo.sh)"),
            Hosting::Online => format!("{branch} (Odoo Online)"),
        })
        .collect();
    Some(format!(
        "[Odoo source to use: {}. Read it by passing each as `version` to odoo_model \
and odoo_where_used. No database is needed for this.]",
        named.join(" and ")
    ))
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
    /// What was said while this AI was away, when it takes over the session.
    handover: Option<String>,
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
    // Another AI takes over: it is told what was said while it was away.
    let mut handover = None;
    if meta.provider != assistant.provider {
        if meta.started {
            let entries = workspace.read_transcript(session_id)?;
            let (switched, since) =
                workspace.switch_provider(session_id, assistant.provider, entries.len())?;
            meta = switched;
            handover = handover_text(&entries[since.min(entries.len())..]);
        } else {
            meta = workspace.set_provider(session_id, assistant.provider)?;
        }
    }
    // A version token says where the client's Odoo runs: the session remembers it.
    if let Some((_, hosting)) = mentioned_versions(text).first() {
        if meta.hosting != Some(*hosting) {
            meta = workspace.set_hosting(session_id, Some(*hosting))?;
        }
    }
    let cwd = workspace.session_dir(session_id)?;
    // Where the session is now, not where the caller last saw it: the project
    // decides which context and memory the AI may read and write.
    let project = workspace.project_of(session_id)?;
    crate::guides::install(&cwd)?;
    crate::skills::install(workspace, &cwd)?;
    workspace.append_transcript(session_id, &[TranscriptEntry::User { text: text.into() }])?;

    // The AI is told where the client's Odoo runs with every message, so a change
    // of hosting during a session reaches it; the chat keeps only what was typed.
    let mut warnings = Vec::new();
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
        handover,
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
    // The CLI's own command to shorten the conversation goes as typed.
    let skills = crate::skills::requested(workspace, text);
    let prompt = if text.trim() == COMPACT {
        COMPACT.to_string()
    } else {
        Prompt {
            skills: skills.as_deref(),
            hosting: meta.hosting,
            version: meta.version.as_deref(),
            project: context.project_prompt.as_deref(),
            access: meta.access,
            handover: context.handover.as_deref(),
            text,
        }
        .render()
    };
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
        // The client's linked modules are read where they are.
        read_dirs.extend(
            crate::project_context::read(workspace, &context.project)?
                .module_folders
                .into_iter()
                .map(|f| std::path::PathBuf::from(f.path)),
        );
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
