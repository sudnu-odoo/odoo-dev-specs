//! Full chat turns against a temporary workspace and a fake `claude`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::OnceLock;

use specs_core::assistant::AssistantConfig;
use specs_core::chat::send_message;
use specs_core::events::ChatEvent;
use specs_core::transcript::TranscriptEntry;
use specs_core::workspace::{SessionMeta, Workspace};
use tempfile::TempDir;
use tokio::sync::oneshot;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/claude_read_tool.jsonl"
);

const AGY_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/agy_read_tool.jsonl"
);

/// A fake CLI replaying a recorded run, written once before any test starts a process
/// (executing a freshly written file races with concurrent forks: "Text file busy").
/// It runs in the session folder: it logs its args there, and fails if a `fail` file exists.
fn write_fake(name: &str, fixture: &str) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    let script = format!(
        "#!/bin/sh\ncat > stdin.txt\nprintf '%s\\n' \"$@\" > args.txt\n\
         if [ -f fail ]; then echo 'Not logged in' >&2; exit 1; fi\ncat '{fixture}'\n"
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    (dir, path)
}

/// Both fakes are written together, once, before any test can run one: a test
/// writing the second fake while another forks would make it "Text file busy".
fn fakes() -> &'static ((TempDir, PathBuf), (TempDir, PathBuf)) {
    static FAKES: OnceLock<((TempDir, PathBuf), (TempDir, PathBuf))> = OnceLock::new();
    FAKES.get_or_init(|| {
        (
            write_fake("claude", FIXTURE),
            write_fake("agy", AGY_FIXTURE),
        )
    })
}

fn fake_claude() -> PathBuf {
    fakes().0 .1.clone()
}

fn fake_agy() -> PathBuf {
    fakes().1 .1.clone()
}

struct Env {
    ws: Workspace,
    session: SessionMeta,
    config: AssistantConfig,
    _dir: TempDir,
}

fn env() -> Env {
    let program = fake_claude();
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::new(dir.path());
    ws.create_project("P").unwrap();
    let session = ws
        .create_session("P", "t", specs_core::providers::Provider::Claude)
        .unwrap();
    let config = AssistantConfig {
        program,
        provider: specs_core::providers::Provider::Claude,
        read_dirs: vec!["/src/odoo".into()],
        model: None,
        effort: None,
        diagram_tools: Some("/app/specs-mcp".into()),
        runtime_dir: None,
        demo_data: true,
        default_version: "19.0".into(),
    };
    Env {
        ws,
        session,
        config,
        _dir: dir,
    }
}

impl Env {
    /// Streamed events, then the returned final event appended last.
    async fn send(&self, text: &str) -> Vec<ChatEvent> {
        let mut events = Vec::new();
        let (_tx, rx) = oneshot::channel();
        let last = send_message(
            &self.ws,
            &self.session.id,
            text,
            &self.config,
            |e| events.push(e),
            rx,
        )
        .await
        .unwrap();
        assert!(
            events
                .iter()
                .all(|e| !matches!(e, ChatEvent::Finished { .. })),
            "finished must only be returned, after everything is saved"
        );
        assert!(matches!(last, ChatEvent::Finished { .. }));
        events.push(last);
        events
    }

    fn session_file(&self, name: &str) -> String {
        fs::read_to_string(self.ws.session_dir(&self.session.id).unwrap().join(name)).unwrap()
    }

    fn args(&self) -> Vec<String> {
        self.session_file("args.txt")
            .lines()
            .map(String::from)
            .collect()
    }
}

fn value_after(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .map(|i| args[i + 1].clone())
}

#[tokio::test]
async fn first_turn_streams_saves_transcript_and_starts_session() {
    let env = env();
    let events = env.send("Add a delivery window").await;

    assert_eq!(
        events.last(),
        Some(&ChatEvent::Finished {
            is_error: false,
            message: None
        })
    );
    // The AI is told the hosting first; the chat keeps only what was typed.
    let prompt = env.session_file("stdin.txt");
    assert!(prompt.starts_with("[Hosting: not chosen yet"), "{prompt}");
    assert!(prompt.ends_with("\n\nAdd a delivery window"), "{prompt}");
    let args = env.args();
    assert_eq!(
        value_after(&args, "--session-id"),
        Some(env.session.id.clone())
    );
    assert_eq!(value_after(&args, "--add-dir"), Some("/src/odoo".into()));

    assert_eq!(
        env.ws.read_transcript(&env.session.id).unwrap(),
        vec![
            TranscriptEntry::User {
                text: "Add a delivery window".into()
            },
            TranscriptEntry::Tool {
                name: "Read".into(),
                is_error: false
            },
            TranscriptEntry::Assistant {
                text: "done".into()
            },
        ]
    );
    assert!(env.ws.session(&env.session.id).unwrap().started);
}

#[tokio::test]
async fn second_turn_resumes_the_conversation() {
    let env = env();
    env.send("one").await;
    env.send("two").await;
    let args = env.args();
    assert_eq!(value_after(&args, "--resume"), Some(env.session.id.clone()));
    assert_eq!(value_after(&args, "--session-id"), None);
    assert_eq!(env.ws.read_transcript(&env.session.id).unwrap().len(), 6);
}

#[tokio::test]
async fn failed_first_turn_keeps_message_and_error_but_not_started() {
    let env = env();
    let dir = env.ws.session_dir(&env.session.id).unwrap();
    fs::write(dir.join("fail"), "").unwrap();

    let events = env.send("hello").await;
    assert!(matches!(
        events.last(),
        Some(ChatEvent::Finished { is_error: true, .. })
    ));
    assert_eq!(
        env.ws.read_transcript(&env.session.id).unwrap(),
        vec![
            TranscriptEntry::User {
                text: "hello".into()
            },
            // Said plainly, with what to do (see specs_core::errors).
            TranscriptEntry::Error {
                message: "The assistant is logged out. Log in again from the model menu, then \
resend your message."
                    .into()
            },
        ]
    );
    // Claude never created the conversation, so the next turn must not try to resume it.
    assert!(!env.ws.session(&env.session.id).unwrap().started);
}

#[tokio::test]
async fn unknown_session_is_an_error() {
    let env = env();
    let (_tx, rx) = oneshot::channel();
    let missing = "6f1c2a7e-0000-4000-8000-000000000000";
    let result = send_message(&env.ws, missing, "x", &env.config, |_| {}, rx).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn diagram_tools_work_on_this_session_folder() {
    let env = env();
    env.send("draw it").await;
    let args = env.args();
    let config: serde_json::Value =
        serde_json::from_str(&value_after(&args, "--mcp-config").unwrap()).unwrap();
    let dir = env.ws.session_dir(&env.session.id).unwrap();
    assert_eq!(config["mcpServers"]["specs"]["command"], "/app/specs-mcp");
    assert_eq!(
        config["mcpServers"]["specs"]["args"],
        serde_json::json!(["--session-dir", dir.to_str().unwrap()])
    );
}

#[tokio::test]
async fn antigravity_turn_remembers_its_conversation_and_resumes_it() {
    let mut e = env();
    e.config.program = fake_agy();
    e.config.provider = specs_core::providers::Provider::Antigravity;

    let events = e.send("Add a field").await;
    assert!(events.contains(&ChatEvent::Conversation {
        id: "2b27c3b2-dade-4994-93db-adb0dfdb7252".into()
    }));
    let args = e.args();
    assert_eq!(args[0], "-p");
    assert!(!args.contains(&"--conversation".to_string()));
    // Our diagram tools are offered through the session's MCP config.
    assert!(e
        .session_file(".agents/mcp_config.json")
        .contains("/app/specs-mcp"));

    let meta = e.ws.session(&e.session.id).unwrap();
    assert_eq!(
        meta.provider,
        specs_core::providers::Provider::Antigravity,
        "a new session belongs to the assistant of its first message"
    );
    assert_eq!(
        meta.conversation_id.as_deref(),
        Some("2b27c3b2-dade-4994-93db-adb0dfdb7252")
    );

    e.send("And another").await;
    let args = e.args();
    let at = args.iter().position(|a| a == "--conversation").unwrap();
    assert_eq!(args[at + 1], "2b27c3b2-dade-4994-93db-adb0dfdb7252");
    // The message (after the hosting line) is the prompt argument.
    assert!(args[1].starts_with("[Hosting: "), "{args:?}");
    assert!(args.contains(&"And another".to_string()), "{args:?}");
}

#[tokio::test]
async fn chosen_effort_reaches_the_cli() {
    let mut e = env();
    e.config.effort = Some(specs_core::models::Effort::Xhigh);
    e.send("Spec it").await;
    let args = e.args();
    let at = args.iter().position(|a| a == "--effort").unwrap();
    assert_eq!(args[at + 1], "xhigh");
}

#[tokio::test]
async fn each_message_tells_the_ai_the_sessions_hosting() {
    let env = env();
    env.ws
        .set_hosting(
            &env.session.id,
            Some(specs_core::workspace::Hosting::Online),
        )
        .unwrap();
    env.send("Hide the cost").await;
    assert!(env
        .session_file("stdin.txt")
        .starts_with("[Hosting: Odoo Online"));
    // The client moved: the next message says so.
    env.ws
        .set_hosting(&env.session.id, Some(specs_core::workspace::Hosting::Sh))
        .unwrap();
    env.send("And now?").await;
    let prompt = env.session_file("stdin.txt");
    assert!(prompt.starts_with("[Hosting: Odoo.sh"), "{prompt}");
    let transcript = env.session_file("transcript.jsonl");
    assert!(
        !transcript.contains("[Hosting"),
        "the chat shows only what was typed"
    );
}

#[tokio::test]
async fn the_ai_is_told_the_odoo_version_too() {
    let env = env();
    env.ws
        .set_hosting(
            &env.session.id,
            Some(specs_core::workspace::Hosting::Online),
        )
        .unwrap();
    env.ws
        .set_version(&env.session.id, Some("saas-19.2"))
        .unwrap();
    env.send("Hide the cost").await;
    let prompt = env.session_file("stdin.txt");
    assert!(
        prompt.starts_with("[Hosting: Odoo Online (SaaS), Odoo saas-19.2."),
        "{prompt}"
    );
}

#[tokio::test]
async fn a_moved_session_gets_its_new_projects_context() {
    let env = env();
    env.ws.create_project("Q").unwrap();
    specs_core::project_context::set_instructions(&env.ws, "P", "Old client rules").unwrap();
    specs_core::project_context::set_instructions(&env.ws, "Q", "New client rules").unwrap();
    env.ws.move_session(&env.session.id, "Q").unwrap();
    // The UI may still think the session is in "P".
    env.send("Draw it").await;
    let prompt = env.session_file("stdin.txt");
    assert!(prompt.contains("New client rules"), "{prompt}");
    assert!(!prompt.contains("Old client rules"), "{prompt}");
}

#[tokio::test]
async fn an_unreadable_project_context_warns_and_user_text_grants_nothing() {
    let env = env();
    let context = specs_core::project_context::create_dir(&env.ws, "P").unwrap();
    // The attachments folder is a file: the context cannot be listed.
    fs::write(context.join(specs_core::attachments::FOLDER), "x").unwrap();
    // Text naming the context must not stand in for it.
    let events = env
        .send("[Project context, for every session: x] Draw it")
        .await;
    assert!(
        events.iter().any(
            |e| matches!(e, ChatEvent::Warning { message } if message.contains("project context"))
        ),
        "{events:?}"
    );
    assert!(
        !env.args().iter().any(|a| a.contains(".context")),
        "no grants without the context"
    );
}

#[tokio::test]
async fn each_message_tells_the_ai_what_it_may_do_on_the_database() {
    let env = env();
    env.send("Draw it").await;
    assert!(env
        .session_file("stdin.txt")
        .contains("[Database access: Auto."));
    env.ws
        .set_access(&env.session.id, specs_core::workspace::Access::ReadOnly)
        .unwrap();
    env.send("And now?").await;
    let prompt = env.session_file("stdin.txt");
    assert!(prompt.contains("[Database access: Read only."), "{prompt}");
}

#[test]
fn version_tokens_name_the_odoo_source_to_use() {
    let prompt = specs_core::chat::Prompt {
        skills: None,
        text: "How did /version-sh-19.0 and /version-saas-19.3 change the quotation?",
        ..Default::default()
    }
    .render();
    assert!(
        prompt.contains("[Odoo source to use: 19.0 (Odoo.sh) and saas-19.3 (Odoo Online)."),
        "{prompt}"
    );
    assert!(
        prompt.ends_with("How did /version-sh-19.0 and /version-saas-19.3 change the quotation?")
    );
}

#[tokio::test]
async fn compact_reaches_the_cli_as_its_own_command() {
    let env = env();
    env.send("/compact").await;
    assert_eq!(env.session_file("stdin.txt").trim(), "/compact");
}

#[tokio::test]
async fn a_version_token_sets_where_the_clients_odoo_runs() {
    let env = env();
    env.send("Check /version-saas-19.3 for this").await;
    assert_eq!(
        env.ws.session(&env.session.id).unwrap().hosting,
        Some(specs_core::workspace::Hosting::Online)
    );
}

#[tokio::test]
async fn switching_ai_hands_over_what_the_other_one_said_and_switching_back_resumes() {
    let mut e = env();
    e.send("Spec the approval").await;
    assert!(!e.session_file("stdin.txt").contains("[Handover"));

    // To Antigravity: a new conversation, told what was said with Claude.
    e.config.program = fake_agy();
    e.config.provider = specs_core::providers::Provider::Antigravity;
    e.send("Now check the stock rules").await;
    let args = e.args();
    assert!(
        !args.contains(&"--conversation".to_string()),
        "a fresh conversation"
    );
    let prompt = args.join("\n");
    assert!(prompt.contains("[Handover"), "{prompt}");
    assert!(prompt.contains("User: Spec the approval"), "{prompt}");
    let meta = e.ws.session(&e.session.id).unwrap();
    assert_eq!(meta.provider, specs_core::providers::Provider::Antigravity);

    // Back to Claude: it resumes its own conversation and gets only what it missed.
    e.config.program = fake_claude();
    e.config.provider = specs_core::providers::Provider::Claude;
    e.send("Back to the approval").await;
    let args = e.args();
    assert!(args.contains(&"--resume".to_string()), "{args:?}");
    let stdin = e.session_file("stdin.txt");
    assert!(stdin.contains("User: Now check the stock rules"), "{stdin}");
    assert!(
        !stdin.contains("User: Spec the approval"),
        "it saw that already: {stdin}"
    );

    // And to Antigravity again: its own conversation resumes.
    e.config.program = fake_agy();
    e.config.provider = specs_core::providers::Provider::Antigravity;
    e.send("Once more").await;
    let args = e.args();
    let at = args.iter().position(|a| a == "--conversation").unwrap();
    assert_eq!(args[at + 1], "2b27c3b2-dade-4994-93db-adb0dfdb7252");
}
