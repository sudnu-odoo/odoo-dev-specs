//! Builds the `claude` command line for one chat turn.

use std::path::PathBuf;

/// Tools the assistant may use: read-only access to the Odoo source and the session.
pub const ALLOWED_TOOLS: &str = "Read,Grep,Glob";

/// How the assistant writes specs (the spec-writing skill), given to every provider.
/// Kept as Markdown next to this file so it can be read and edited as a document.
pub const SYSTEM_PROMPT: &str = include_str!("spec_skill.md");

/// Everything needed to run one turn of a session.
#[derive(Debug, Clone)]
pub struct TurnSpec {
    /// Our session id, reused as Claude Code's session id.
    pub session_id: String,
    /// False for the first turn (creates the Claude session), true afterwards (resumes it).
    pub resume: bool,
    /// Extra read-only directories, e.g. the Odoo source checkouts.
    pub read_dirs: Vec<PathBuf>,
    /// Files the assistant may change (the project memory), and nothing else.
    pub write_files: Vec<PathBuf>,
    /// Model alias or id; `None` uses the CLI default.
    pub model: Option<String>,
    /// Reasoning effort (`low`..`max`); `None` uses the CLI default.
    pub effort: Option<crate::models::Effort>,
    /// The diagram tools server for this session, when available.
    pub diagram_tools: Option<DiagramTools>,
}

/// `specs-mcp` started by Claude Code for one session folder.
#[derive(Debug, Clone)]
pub struct DiagramTools {
    pub program: PathBuf,
    pub session_dir: PathBuf,
    /// Local Odoo runtime folder, enabling Odoo screenshots.
    pub runtime_dir: Option<PathBuf>,
    /// Load Odoo demo data into screenshot databases (realistic records).
    pub demo_data: bool,
}

/// Name of our MCP server; its tools appear to Claude as `mcp__specs__<tool>`.
pub const MCP_SERVER_NAME: &str = "specs";

pub(crate) fn mcp_args(tools: &DiagramTools) -> Vec<String> {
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
    args
}

/// Arguments for `claude`. The prompt itself is sent on stdin.
pub fn args(spec: &TurnSpec) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--setting-sources",
        "project",
        "--strict-mcp-config",
        "--append-system-prompt",
        SYSTEM_PROMPT,
    ]
    .map(String::from)
    .into();
    // Edit and Write exist only when there is a file to change, and the rule below
    // lets them change that file alone: headless runs refuse anything else.
    let tools = if spec.write_files.is_empty() {
        ALLOWED_TOOLS.to_string()
    } else {
        format!("{ALLOWED_TOOLS},Edit,Write")
    };
    a.extend(["--tools".to_string(), tools]);
    // Rules for absolute paths start with "//".
    let mut allowed = ALLOWED_TOOLS.to_string();
    for file in &spec.write_files {
        // An Edit rule covers every file-editing tool, Write included.
        allowed.push_str(&format!(",Edit(/{})", file.display()));
    }
    match &spec.diagram_tools {
        Some(tools) => {
            let config = serde_json::json!({ "mcpServers": { MCP_SERVER_NAME: {
                "command": tools.program,
                "args": mcp_args(tools),
            }}});
            a.extend([
                "--mcp-config".to_string(),
                config.to_string(),
                "--allowedTools".to_string(),
                // Pre-approve every tool of our server (headless runs cannot ask the user).
                format!("{allowed},mcp__{MCP_SERVER_NAME}"),
            ]);
        }
        None => a.extend(["--allowedTools".to_string(), allowed]),
    }
    // Screenshots are described to the assistant as text (what is where); opening one
    // as a picture costs tens of thousands of tokens on every later step.
    a.extend([
        "--disallowedTools".to_string(),
        // Screens are known from odoo_views (exact, in seconds) and taken by
        // spec_build: no screenshots to look around.
        format!("Read(./screenshots/**),mcp__{MCP_SERVER_NAME}__odoo_screenshots"),
    ]);
    let session_flag = if spec.resume {
        "--resume"
    } else {
        "--session-id"
    };
    a.extend([session_flag.to_string(), spec.session_id.clone()]);
    for dir in &spec.read_dirs {
        a.extend(["--add-dir".to_string(), dir.display().to_string()]);
    }
    if let Some(model) = &spec.model {
        a.extend(["--model".to_string(), model.clone()]);
    }
    if let Some(effort) = spec.effort {
        a.extend(["--effort".to_string(), effort.as_str().into()]);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(resume: bool) -> TurnSpec {
        TurnSpec {
            session_id: "abc".into(),
            resume,
            read_dirs: vec!["/src/odoo".into(), "/src/enterprise".into()],
            write_files: vec![],
            model: None,
            effort: None,
            diagram_tools: None,
        }
    }

    #[test]
    fn effort_is_passed_only_when_chosen() {
        assert!(!args(&spec(false)).contains(&"--effort".to_string()));
        let mut s = spec(false);
        s.effort = Some(crate::models::Effort::High);
        assert_eq!(value_after(&args(&s), "--effort"), Some("high"));
    }

    #[test]
    fn diagram_tools_are_offered_and_preapproved_for_the_session() {
        let mut s = spec(false);
        s.diagram_tools = Some(DiagramTools {
            program: "/app/specs-mcp".into(),
            session_dir: "/home/u/OdooSpecs/Acme/abc".into(),
            runtime_dir: None,
            demo_data: true,
        });
        let a = args(&s);
        let config: serde_json::Value =
            serde_json::from_str(value_after(&a, "--mcp-config").unwrap()).unwrap();
        assert_eq!(
            config,
            serde_json::json!({"mcpServers": {"specs": {
                "command": "/app/specs-mcp",
                "args": ["--session-dir", "/home/u/OdooSpecs/Acme/abc"],
            }}})
        );
        assert_eq!(
            value_after(&a, "--allowedTools"),
            Some("Read,Grep,Glob,mcp__specs")
        );
        assert_eq!(
            value_after(&a, "--tools"),
            Some(ALLOWED_TOOLS),
            "built-in tools unchanged"
        );
        assert!(
            SYSTEM_PROMPT.contains("diagram_"),
            "the prompt explains the diagram tools"
        );
    }

    #[test]
    fn the_runtime_is_passed_on_for_screenshots() {
        let mut s = spec(false);
        s.diagram_tools = Some(DiagramTools {
            program: "/app/specs-mcp".into(),
            session_dir: "/s".into(),
            runtime_dir: Some("/home/u/.local/share/odoo-dev-specs/runtime".into()),
            demo_data: true,
        });
        let a = args(&s);
        let config: serde_json::Value =
            serde_json::from_str(value_after(&a, "--mcp-config").unwrap()).unwrap();
        assert_eq!(
            config["mcpServers"]["specs"]["args"],
            serde_json::json!([
                "--session-dir",
                "/s",
                "--runtime-dir",
                "/home/u/.local/share/odoo-dev-specs/runtime"
            ])
        );
        assert!(SYSTEM_PROMPT.contains("odoo_views"));
    }

    #[test]
    fn screenshots_cannot_be_opened_as_pictures() {
        let a = args(&spec(false));
        assert_eq!(
            value_after(&a, "--disallowedTools"),
            Some("Read(./screenshots/**),mcp__specs__odoo_screenshots")
        );
    }

    #[test]
    fn the_spec_skill_keeps_its_key_rules() {
        for rule in [
            "Every element that changes or matters is outlined, with an arrow to its own note",
            "Never abstract flow charts",
            "a storyboard, one screenshot per state",
            "AS-IS section first",
            "odoo_where_used",
            "stacked top to bottom",
            "Colours carry no meaning",
            "One document creating another",
            "Never ask for, read or reproduce customer data",
            "Test cases",
            "go in your chat answer, not in the drawing",
            "guides/spec-patterns.md",
            "[NEW] Approver (x_approver), many2one to res.users",
            "never method, report, group or setting names",
            "never how it is built",
            "never code",
            "Reply in the language of the user's latest message",
            "never a tab: the tab holding the fields your notes point at",
            "call odoo_views once with every model the spec shows",
            "never at a name from memory",
            "or `tab` (a new tab it goes in",
            "it is shown for the screenshot",
            "Build the whole spec with one spec_build call",
            "prototype",
            "send the whole corrected plan to spec_build again",
            "The user does not run tools",
            "Check what is possible first",
            "Look for the Odoo way first",
            "If everything can be done: do not report a check",
            "talk it through in the chat like a colleague would",
            "Do not mention Studio and never use `x_studio_` names",
            "never take them as facts",
            "Never suggest moving the client to another hosting",
            "## Guides",
            "Never give time, effort or cost estimates",
        ] {
            assert!(SYSTEM_PROMPT.contains(rule), "missing: {rule}");
        }
    }

    #[test]
    fn no_demo_data_is_passed_to_the_tools() {
        let mut s = spec(false);
        s.diagram_tools = Some(DiagramTools {
            program: "/app/specs-mcp".into(),
            session_dir: "/s".into(),
            runtime_dir: Some("/rt".into()),
            demo_data: false,
        });
        let config: serde_json::Value =
            serde_json::from_str(value_after(&args(&s), "--mcp-config").unwrap()).unwrap();
        assert_eq!(
            config["mcpServers"]["specs"]["args"],
            serde_json::json!([
                "--session-dir",
                "/s",
                "--runtime-dir",
                "/rt",
                "--no-demo-data"
            ])
        );
    }

    #[test]
    fn without_diagram_tools_no_mcp_server_is_configured() {
        let a = args(&spec(false));
        assert_eq!(value_after(&a, "--mcp-config"), None);
        assert_eq!(value_after(&a, "--allowedTools"), Some(ALLOWED_TOOLS));
    }

    fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| a == flag)
            .map(|i| args[i + 1].as_str())
    }

    #[test]
    fn headless_streaming_output() {
        let a = args(&spec(false));
        assert_eq!(a[0], "-p");
        assert_eq!(value_after(&a, "--output-format"), Some("stream-json"));
        assert!(a.contains(&"--verbose".to_string()));
        assert!(a.contains(&"--include-partial-messages".to_string()));
    }

    #[test]
    fn locked_down_to_read_only_tools_and_no_user_settings() {
        let a = args(&spec(false));
        assert_eq!(value_after(&a, "--tools"), Some(ALLOWED_TOOLS));
        assert_eq!(value_after(&a, "--allowedTools"), Some(ALLOWED_TOOLS));
        assert_eq!(value_after(&a, "--setting-sources"), Some("project"));
        assert!(a.contains(&"--strict-mcp-config".to_string()));
        assert_eq!(
            value_after(&a, "--append-system-prompt"),
            Some(SYSTEM_PROMPT)
        );
    }

    #[test]
    fn first_turn_sets_session_id_later_turns_resume() {
        let first = args(&spec(false));
        assert_eq!(value_after(&first, "--session-id"), Some("abc"));
        assert!(!first.contains(&"--resume".to_string()));
        let next = args(&spec(true));
        assert_eq!(value_after(&next, "--resume"), Some("abc"));
        assert!(!next.contains(&"--session-id".to_string()));
    }

    #[test]
    fn only_the_files_given_may_be_changed() {
        let mut s = spec(false);
        s.write_files = vec!["/p/.context/memory.md".into()];
        assert_eq!(
            value_after(&args(&s), "--allowedTools"),
            Some("Read,Grep,Glob,Edit(//p/.context/memory.md)")
        );
        assert_eq!(
            value_after(&args(&s), "--tools"),
            Some("Read,Grep,Glob,Edit,Write")
        );
        assert_eq!(
            value_after(&args(&spec(false)), "--tools"),
            Some(ALLOWED_TOOLS)
        );
    }

    #[test]
    fn each_read_dir_is_added() {
        let a = args(&spec(false));
        let dirs: Vec<_> = a
            .windows(2)
            .filter(|w| w[0] == "--add-dir")
            .map(|w| w[1].as_str())
            .collect();
        assert_eq!(dirs, ["/src/odoo", "/src/enterprise"]);
    }

    #[test]
    fn model_only_when_chosen() {
        assert_eq!(value_after(&args(&spec(false)), "--model"), None);
        let mut s = spec(false);
        s.model = Some("sonnet".into());
        assert_eq!(value_after(&args(&s), "--model"), Some("sonnet"));
    }
}
