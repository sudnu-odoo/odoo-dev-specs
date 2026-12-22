//! What every assistant gets, whichever CLI answers: the app's configuration, one
//! turn's inputs, the spec-writing instructions and the diagram tools server.
//! The adapters ([`crate::claude`], [`crate::antigravity`]) turn these into a
//! command line.

use std::path::PathBuf;

use crate::events::ChatEvent;
use crate::models::Effort;
use crate::providers::Provider;

/// How to run the AI assistant on this machine. The same shared context (source
/// dirs, diagram tools, Odoo runtime, demo data) is used whichever provider answers.
#[derive(Debug, Clone)]
pub struct AssistantConfig {
    pub program: PathBuf,
    pub provider: Provider,
    /// Read-only folders for the assistant, e.g. the Odoo source checkouts.
    pub read_dirs: Vec<PathBuf>,
    pub model: Option<String>,
    /// Reasoning effort for the CLI; `None` uses its default.
    pub effort: Option<Effort>,
    /// The `specs-mcp` program giving the assistant diagram tools, when found.
    pub diagram_tools: Option<PathBuf>,
    /// Local Odoo runtime folder, for screenshots of a fresh local Odoo.
    pub runtime_dir: Option<PathBuf>,
    /// Load Odoo demo data into screenshot databases (realistic records).
    pub demo_data: bool,
    /// Odoo version of a project database made for a chat with no version of its own.
    pub default_version: String,
}

/// Everything needed to run one turn of a session. Each adapter documents the
/// fields it cannot honour.
#[derive(Debug, Clone)]
pub struct TurnSpec {
    /// The message as the AI gets it.
    pub prompt: String,
    /// Our session id.
    pub session_id: String,
    /// False for the first turn of the conversation, true afterwards.
    pub resume: bool,
    /// The CLI's own id of the conversation, for CLIs that choose it themselves.
    pub conversation_id: Option<String>,
    /// Extra read-only directories, e.g. the Odoo source checkouts.
    pub read_dirs: Vec<PathBuf>,
    /// Files the assistant may change (the project memory), and nothing else.
    pub write_files: Vec<PathBuf>,
    /// Model alias or id; `None` uses the CLI default.
    pub model: Option<String>,
    /// Reasoning effort; `None` uses the CLI default.
    pub effort: Option<Effort>,
    /// The diagram tools server for this session, when available.
    pub diagram_tools: Option<DiagramTools>,
}

/// `specs-mcp` started by the assistant for one session folder.
#[derive(Debug, Clone)]
pub struct DiagramTools {
    pub program: PathBuf,
    pub session_dir: PathBuf,
    /// Local Odoo runtime folder, enabling Odoo screenshots.
    pub runtime_dir: Option<PathBuf>,
    /// Load Odoo demo data into screenshot databases (realistic records).
    pub demo_data: bool,
}

/// How the assistant writes specs (the spec-writing skill), given to every provider.
/// Kept as Markdown next to this file so it can be read and edited as a document.
pub const SYSTEM_PROMPT: &str = include_str!("spec_skill.md");

/// Name of our MCP server; its tools appear to Claude as `mcp__specs__<tool>`.
pub const MCP_SERVER_NAME: &str = "specs";

/// The `mcpServers` configuration starting our diagram tools, as both CLIs read it.
pub(crate) fn mcp_config(tools: &DiagramTools) -> serde_json::Value {
    let mut args = vec![
        "--session-dir".to_string(),
        tools.session_dir.display().to_string(),
    ];
    if let Some(runtime) = &tools.runtime_dir {
        args.extend(["--runtime-dir".to_string(), runtime.display().to_string()]);
    }
    if !tools.demo_data {
        args.push("--no-demo-data".to_string());
    }
    serde_json::json!({ "mcpServers": { MCP_SERVER_NAME: {
        "command": tools.program,
        "args": args,
    }}})
}

/// The end of a turn as a CLI reported it; a failure without a message gets a
/// generic one.
pub(crate) fn finished(is_error: bool, message: Option<&str>) -> ChatEvent {
    let message = is_error.then(|| {
        message
            .filter(|m| !m.is_empty())
            .unwrap_or("Something went wrong.")
            .to_string()
    });
    ChatEvent::Finished { is_error, message }
}
