//! Builds the `agy` command line for one chat turn, and its per-session MCP config.

use std::path::{Path, PathBuf};

use crate::assistant::{mcp_config, DiagramTools, TurnSpec, MCP_SERVER_NAME, SYSTEM_PROMPT};

/// Arguments for `agy`. Unlike Claude it takes the prompt as an argument, and has no
/// system-prompt flag, so our instructions lead the first message.
///
/// agy names conversations itself, so a turn resumes `spec.conversation_id` and
/// `spec.session_id`/`spec.resume` are unused. `spec.write_files` is ignored: agy
/// documents no rule allowing edits to one file only, so headless runs cannot
/// change the project memory. The diagram tools' server config is written by
/// [`write_mcp_config`]; only their approval is passed here.
///
/// # Errors
/// The prompt is longer than one program argument may be on Linux.
pub fn args(spec: &TurnSpec) -> anyhow::Result<Vec<String>> {
    let prompt = match &spec.conversation_id {
        None => format!(
            "{SYSTEM_PROMPT}\n\n{}\n\n---\n\n{}",
            sources_note(&spec.read_dirs),
            spec.prompt
        ),
        // A leading dash would be read as a flag.
        Some(_) if spec.prompt.starts_with('-') => format!(" {}", spec.prompt),
        Some(_) => spec.prompt.clone(),
    };
    // agy documents no other way to take a plain prompt (its stream-json input
    // has no published message format), and Linux caps one argument.
    anyhow::ensure!(
        prompt.len() < MAX_ARGUMENT,
        "This message is too long for Antigravity: with the instructions, the project's \
context and its memory it takes {} KB, and at most {} KB can be given. Shorten the project's \
instructions or memory, or use Claude for this project.",
        prompt.len().div_ceil(1024),
        MAX_ARGUMENT / 1024
    );
    let mut a: Vec<String> = [
        "-p".to_string(),
        prompt,
        "--output-format".into(),
        "stream-json".into(),
    ]
    .into();
    if spec.diagram_tools.is_some() {
        // Headless runs cannot ask the user: pre-approve every tool of our server.
        let settings = serde_json::json!({ "permissions": { "allow": [format!("mcp({MCP_SERVER_NAME}/*)")] } });
        a.extend(["--settings".to_string(), settings.to_string()]);
    }
    if let Some(id) = &spec.conversation_id {
        a.extend(["--conversation".to_string(), id.clone()]);
    }
    for dir in &spec.read_dirs {
        a.extend(["--add-dir".to_string(), dir.display().to_string()]);
    }
    // agy's own default (Flash High) is slow and quota-hungry: use the app's default.
    let model = spec
        .model
        .clone()
        .unwrap_or_else(|| crate::models::default_model(crate::providers::Provider::Antigravity));
    a.extend(["--model".to_string(), model.clone()]);
    // Some models carry their effort in their id (e.g. gemini-3.8-flash-low): agy
    // refuses a second one, so the chosen effort only applies to the others.
    let model_sets_effort = crate::models::built_in_effort(&model).is_some();
    if let Some(effort) = spec.effort.filter(|_| !model_sets_effort) {
        a.extend(["--effort".to_string(), effort.as_str().into()]);
    }
    Ok(a)
}

/// Linux's longest single argument (`MAX_ARG_STRLEN`), its closing NUL included.
const MAX_ARGUMENT: usize = 128 * 1024;

/// Where the Odoo source is. agy can read `--add-dir` folders but does not tell the
/// model about them, so it would otherwise search the whole disk.
fn sources_note(dirs: &[PathBuf]) -> String {
    if dirs.is_empty() {
        return "No Odoo source is available on this computer for this session: rely on the \
local Odoo screenshots, and do not search the disk for it."
            .into();
    }
    let list: Vec<String> = dirs
        .iter()
        .map(|d| format!("- {}: {}", source_label(d), d.display()))
        .collect();
    format!(
        "The Odoo source (read-only; use the folders of the client's version) is here:\n{}\n\
Search only there, with targeted commands, several at once \
(e.g. `grep -rn \"def action_confirm\" <dir>/addons/sale/models`). \
Do not look for Odoo anywhere else on the disk.",
        list.join("\n")
    )
}

/// "Odoo 19.0 Community" / "Odoo 19.0 Enterprise", read from Odoo's own files: a
/// folder's name (e.g. ~/src/odoo) does not always say its version. Enterprise has no
/// version file: the Community folder next to it tells.
fn source_label(dir: &Path) -> String {
    let version_in = |community: &Path| {
        std::fs::read_to_string(community.join("odoo/release.py"))
            .ok()
            .and_then(|r| odoo_runtime::runtime::release_version(&r))
    };
    let (edition, version) =
        if dir.join("odoo-bin").is_file() || dir.join("odoo/release.py").is_file() {
            ("Community", version_in(dir))
        } else {
            (
                "Enterprise",
                dir.parent().and_then(|p| version_in(&p.join("odoo"))),
            )
        };
    match version {
        Some(v) => format!("Odoo {v} {edition}"),
        None => format!("Odoo {edition}"),
    }
}

/// Write `<session>/.agents/mcp_config.json`, where agy looks for the workspace's MCP servers.
pub fn write_mcp_config(session_dir: &Path, tools: &DiagramTools) -> std::io::Result<()> {
    let dir = session_dir.join(".agents");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("mcp_config.json"), mcp_config(tools).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(conversation: Option<&str>) -> TurnSpec {
        TurnSpec {
            prompt: "Add a field".into(),
            session_id: "s1".into(),
            resume: conversation.is_some(),
            conversation_id: conversation.map(String::from),
            read_dirs: vec!["/src/odoo".into()],
            write_files: vec![],
            model: None,
            effort: None,
            diagram_tools: None,
        }
    }

    fn args(spec: &TurnSpec) -> Vec<String> {
        super::args(spec).unwrap()
    }

    fn value_after<'a>(a: &'a [String], flag: &str) -> Option<&'a str> {
        a.iter().position(|x| x == flag).map(|i| a[i + 1].as_str())
    }

    #[test]
    fn first_turn_leads_with_our_instructions_and_starts_a_new_conversation() {
        let a = args(&spec(None));
        assert_eq!(a[0], "-p");
        assert!(a[1].starts_with(SYSTEM_PROMPT));
        assert!(a[1].ends_with("Add a field"));
        assert_eq!(value_after(&a, "--output-format"), Some("stream-json"));
        assert!(!a.contains(&"--conversation".to_string()));
        assert_eq!(value_after(&a, "--add-dir"), Some("/src/odoo"));
    }

    #[test]
    fn the_first_message_says_where_the_odoo_source_is() {
        // agy gives access to --add-dir folders without telling the model about them,
        // so without this it searches the whole disk for Odoo.
        let a = args(&spec(None));
        assert!(a[1].contains("/src/odoo"), "{}", a[1]);
        assert!(a[1].contains("grep"));
        let mut none = spec(None);
        none.read_dirs.clear();
        assert!(args(&none)[1].contains("No Odoo source"));
        // Later turns stay short.
        assert!(!args(&spec(Some("c")))[1].contains("/src/odoo"));
    }

    #[test]
    fn each_source_folder_is_labelled_with_its_version_and_edition() {
        // A folder like ~/src/odoo does not say its version: Odoo's own files do.
        let home = tempfile::tempdir().unwrap();
        let community = home.path().join("src/odoo");
        let enterprise = home.path().join("src/enterprise");
        std::fs::create_dir_all(community.join("odoo")).unwrap();
        std::fs::create_dir_all(&enterprise).unwrap();
        std::fs::write(
            community.join("odoo/release.py"),
            "version_info = (19, 0, 0, FINAL, 0, '')\n",
        )
        .unwrap();
        let mut s = spec(None);
        s.read_dirs = vec![community.clone(), enterprise.clone()];
        let first = &args(&s)[1];
        assert!(
            first.contains(&format!("- Odoo 19.0 Community: {}", community.display())),
            "{first}"
        );
        assert!(
            first.contains(&format!("- Odoo 19.0 Enterprise: {}", enterprise.display())),
            "{first}"
        );
    }

    #[test]
    fn without_a_chosen_model_the_balanced_one_is_used() {
        // agy's own default thinks longest and uses the most quota.
        assert_eq!(
            value_after(&args(&spec(None)), "--model"),
            Some("gemini-3.8-flash-medium")
        );
    }

    #[test]
    fn later_turns_resume_the_conversation_with_the_bare_message() {
        let a = args(&spec(Some("conv-1")));
        assert_eq!(a[1], "Add a field");
        assert_eq!(value_after(&a, "--conversation"), Some("conv-1"));
    }

    #[test]
    fn a_message_starting_with_a_dash_is_not_taken_for_a_flag() {
        let mut s = spec(Some("c"));
        s.prompt = "-1 day".into();
        assert!(!args(&s)[1].starts_with('-'));
    }

    #[test]
    fn a_prompt_too_long_for_one_argument_is_refused_with_a_reason() {
        // Linux refuses to start a program with one argument over 128 KiB (E2BIG).
        let mut s = spec(Some("c"));
        s.prompt = "x".repeat(200 * 1024);
        let err = super::args(&s).unwrap_err();
        assert!(
            err.to_string().contains("too long for Antigravity"),
            "{err}"
        );
        s.prompt = "x".repeat(100 * 1024);
        assert!(super::args(&s).is_ok());
    }

    #[test]
    fn model_is_passed_when_chosen() {
        let mut s = spec(None);
        s.model = Some("claude-sonnet-4-6".into());
        assert_eq!(value_after(&args(&s), "--model"), Some("claude-sonnet-4-6"));
    }

    #[test]
    fn effort_is_passed_when_chosen() {
        let mut s = spec(None);
        s.model = Some("claude-sonnet-4-6".into());
        s.effort = Some(crate::models::Effort::Low);
        assert_eq!(value_after(&args(&s), "--effort"), Some("low"));
    }

    #[test]
    fn effort_is_left_out_for_models_whose_name_sets_it() {
        // agy refuses "--model gemini-3.8-flash-low --effort medium".
        for model in [
            "gemini-3.8-flash-low",
            "gemini-3.8-flash-high",
            "gpt-oss-120b-medium",
        ] {
            let mut s = spec(None);
            s.model = Some(model.into());
            s.effort = Some(crate::models::Effort::Medium);
            assert!(!args(&s).contains(&"--effort".to_string()), "{model}");
        }
        let mut s = spec(None);
        s.model = Some("claude-sonnet-4-6".into());
        s.effort = Some(crate::models::Effort::High);
        assert_eq!(value_after(&args(&s), "--effort"), Some("high"));
    }

    #[test]
    fn diagram_tools_are_preapproved_for_this_run_only() {
        let mut s = spec(None);
        s.diagram_tools = Some(DiagramTools {
            program: "/app/specs-mcp".into(),
            session_dir: "/s".into(),
            runtime_dir: None,
            demo_data: true,
        });
        let a = args(&s);
        let settings: serde_json::Value =
            serde_json::from_str(value_after(&a, "--settings").unwrap()).unwrap();
        assert_eq!(
            settings,
            serde_json::json!({"permissions": {"allow": ["mcp(specs/*)"]}})
        );
    }

    #[test]
    fn mcp_config_is_written_where_agy_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let tools = DiagramTools {
            program: "/app/specs-mcp".into(),
            session_dir: dir.path().into(),
            runtime_dir: None,
            demo_data: true,
        };
        write_mcp_config(dir.path(), &tools).unwrap();
        let config: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join(".agents/mcp_config.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(config["mcpServers"]["specs"]["command"], "/app/specs-mcp");
        let args = config["mcpServers"]["specs"]["args"].as_array().unwrap();
        assert_eq!(args[0], "--session-dir");
    }
}
