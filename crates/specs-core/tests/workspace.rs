//! Session workspace against a real (temporary) file system.

use std::fs;
use std::thread::sleep;
use std::time::Duration;

use serde_json::Value;
use specs_core::providers::Provider;
use specs_core::transcript::TranscriptEntry;
use specs_core::workspace::{Hosting, Workspace};
use tempfile::TempDir;

fn workspace() -> (Workspace, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    (Workspace::new(dir.path().join("OdooSpecs")), dir)
}

#[test]
fn new_workspace_is_empty_and_root_is_created() {
    let (ws, _d) = workspace();
    assert!(ws.list().unwrap().is_empty());
    assert!(ws.root().is_dir());
}

#[test]
fn session_folder_layout() {
    let (ws, _d) = workspace();
    ws.create_project("Acme Corp").unwrap();
    let s = ws
        .create_session("Acme Corp", "Delivery window", Provider::Claude)
        .unwrap();
    assert_eq!(s.title, "Delivery window");
    assert_eq!(s.provider, Provider::Claude);
    assert!(!s.started);

    let dir = ws.session_dir(&s.id).unwrap();
    assert_eq!(dir, ws.root().join("Acme Corp").join(&s.id));
    assert!(dir.join("screenshots").is_dir());
    let meta: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("session.json")).unwrap()).unwrap();
    assert_eq!(meta["title"], "Delivery window");
    let scene: Value = serde_json::from_str(&ws.read_scene(&s.id).unwrap()).unwrap();
    assert_eq!(scene["type"], "excalidraw");
    assert_eq!(scene["elements"], Value::Array(vec![]));
}

#[test]
fn invalid_project_names_are_rejected() {
    let (ws, _d) = workspace();
    for bad in ["", "  ", ".", "..", "a/b", ".hidden", "a\\b"] {
        assert!(ws.create_project(bad).is_err(), "accepted {bad:?}");
    }
    assert!(ws.list().unwrap().is_empty());
}

#[test]
fn project_names_are_trimmed_and_unique() {
    let (ws, _d) = workspace();
    ws.create_project("  Acme ").unwrap();
    assert!(ws.create_project("Acme").is_err());
    assert_eq!(ws.list().unwrap()[0].name, "Acme");
}

#[test]
fn projects_by_name_sessions_newest_first() {
    let (ws, _d) = workspace();
    ws.create_project("Zeta").unwrap();
    ws.create_project("Alpha").unwrap();
    let first = ws
        .create_session("Alpha", "first", Provider::Claude)
        .unwrap();
    sleep(Duration::from_millis(5));
    let second = ws
        .create_session("Alpha", "second", Provider::Claude)
        .unwrap();
    sleep(Duration::from_millis(5));
    ws.mark_started(&first.id).unwrap();

    let list = ws.list().unwrap();
    assert_eq!(
        list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["Alpha", "Zeta"]
    );
    let ids: Vec<_> = list[0].sessions.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, [first.id.as_str(), second.id.as_str()]);
    assert!(list[0].sessions[0].started);
}

#[test]
fn rename_and_delete_session() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let s = ws.create_session("P", "old", Provider::Claude).unwrap();
    assert_eq!(ws.rename_session(&s.id, "  new ").unwrap().title, "new");
    assert_eq!(ws.session(&s.id).unwrap().title, "new");
    assert!(ws.rename_session(&s.id, " ").is_err());

    let dir = ws.session_dir(&s.id).unwrap();
    ws.delete_session(&s.id).unwrap();
    assert!(!dir.exists());
    assert!(ws.session(&s.id).is_err());
}

#[test]
fn delete_project_removes_the_client_and_its_sessions() {
    let (ws, d) = workspace();
    ws.create_project("P").unwrap();
    ws.create_project("Q").unwrap();
    let s = ws.create_session("P", "t", Provider::Claude).unwrap();
    ws.delete_project("P").unwrap();
    assert!(ws.session(&s.id).is_err());
    let names: Vec<_> = ws.list().unwrap().into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["Q"]);
    assert!(ws.delete_project("P").is_err(), "already gone");
    for name in ["..", "../outside", "", "/"] {
        assert!(ws.delete_project(name).is_err(), "accepted {name:?}");
    }
    assert!(
        d.path().join("OdooSpecs").is_dir(),
        "the workspace itself stays"
    );
}

fn names(ws: &Workspace) -> Vec<(String, Vec<String>)> {
    ws.list()
        .unwrap()
        .into_iter()
        .map(|p| (p.name, p.sessions.into_iter().map(|s| s.title).collect()))
        .collect()
}

#[test]
fn a_session_needs_no_project() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let s = ws.create_session("", "loose", Provider::Claude).unwrap();
    assert_eq!(
        names(&ws),
        [("".into(), vec!["loose".into()]), ("P".into(), vec![])]
    );
    // Found by its id, whatever project is named with it.
    assert!(ws.session(&s.id).is_ok());
    ws.rename_session(&s.id, "still loose").unwrap();
}

#[test]
fn moving_a_session_never_moves_its_folder() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    ws.create_project("Q").unwrap();
    let s = ws.create_session("P", "s", Provider::Claude).unwrap();
    let dir = ws.session_dir(&s.id).unwrap();

    ws.move_session(&s.id, "Q").unwrap();
    assert_eq!(
        names(&ws),
        [("P".into(), vec![]), ("Q".into(), vec!["s".into()])]
    );
    assert_eq!(
        ws.session_dir(&s.id).unwrap(),
        dir,
        "same folder: chats resume"
    );

    ws.move_session(&s.id, "").unwrap();
    assert_eq!(names(&ws)[0], ("".into(), vec!["s".into()]));
    assert!(ws.move_session(&s.id, "Nope").is_err(), "unknown project");
    let t = ws.create_session("", "t", Provider::Claude).unwrap();
    ws.move_session(&t.id, "P").unwrap();
    assert_eq!(names(&ws)[1], ("P".into(), vec!["t".into()]));
}

#[test]
fn deleting_a_project_keeps_sessions_moved_out_of_it() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    ws.create_project("Q").unwrap();
    let stays = ws.create_session("P", "stays", Provider::Claude).unwrap();
    let gone = ws.create_session("P", "gone", Provider::Claude).unwrap();
    let moved_in = ws
        .create_session("Q", "moved in", Provider::Claude)
        .unwrap();
    ws.move_session(&stays.id, "Q").unwrap();
    ws.move_session(&moved_in.id, "P").unwrap();

    ws.delete_project("P").unwrap();
    assert_eq!(names(&ws), [("Q".into(), vec!["stays".into()])]);
    assert!(ws.session(&gone.id).is_err());
    assert!(ws.session(&moved_in.id).is_err());
    assert!(ws.session(&stays.id).is_ok());
    assert!(ws.move_session(&stays.id, "P").is_err(), "deleted");

    // The name can be used again, empty.
    ws.create_project("P").unwrap();
    assert_eq!(names(&ws)[0], ("P".into(), vec![]));
}

#[test]
fn sessions_and_projects_can_be_pinned_without_reordering() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let s = ws.create_session("P", "s", Provider::Claude).unwrap();
    ws.pin_session(&s.id, true).unwrap();
    ws.pin_project("P", true).unwrap();
    let p = &ws.list().unwrap()[0];
    assert_eq!(p.pinned, Some(true));
    assert_eq!(p.sessions[0].pinned, Some(true));
    assert_eq!(
        p.sessions[0].updated_at, s.updated_at,
        "pinning is not working on it"
    );

    // A pinned session keeps its pin when moved; unpinning clears it.
    ws.move_session(&s.id, "").unwrap();
    assert_eq!(ws.session(&s.id).unwrap().pinned, Some(true));
    ws.pin_session(&s.id, false).unwrap();
    ws.pin_project("P", false).unwrap();
    let all = ws.list().unwrap();
    assert!(all.iter().all(|p| p.pinned != Some(true)));
    assert_ne!(ws.session(&s.id).unwrap().pinned, Some(true));
    assert!(ws.pin_project("Nope", true).is_err());
}

#[test]
fn paths_cannot_escape_the_workspace() {
    let (ws, d) = workspace();
    ws.create_project("P").unwrap();
    fs::create_dir_all(d.path().join("outside")).unwrap();
    for id in ["../outside", "..", "/etc", "not-a-uuid"] {
        assert!(ws.session_dir(id).is_err(), "accepted id {id:?}");
        assert!(ws.delete_session(id).is_err());
    }
    let s = ws.create_session("P", "t", Provider::Claude).unwrap();
    assert!(ws.session_dir(&s.id).is_ok());
    assert!(ws.create_session("../P", "t", Provider::Claude).is_err());
    assert!(ws.move_session(&s.id, "../outside").is_err());
    assert!(d.path().join("outside").exists());
}

#[test]
fn unknown_project_or_session_is_an_error() {
    let (ws, _d) = workspace();
    assert!(ws.create_session("Nope", "t", Provider::Claude).is_err());
    ws.create_project("P").unwrap();
    assert!(ws.session("6f1c2a7e-0000-4000-8000-000000000000").is_err());
}

#[test]
fn scene_round_trip_and_validation() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let s = ws.create_session("P", "t", Provider::Claude).unwrap();
    let scene =
        r#"{"type":"excalidraw","version":2,"elements":[{"id":"x"}],"appState":{},"files":{}}"#;
    ws.write_scene(&s.id, scene).unwrap();
    assert_eq!(ws.read_scene(&s.id).unwrap(), scene);

    assert!(ws.write_scene(&s.id, "not json").is_err());
    assert!(ws.write_scene(&s.id, r#"{"type":"other"}"#).is_err());
    assert_eq!(
        ws.read_scene(&s.id).unwrap(),
        scene,
        "bad writes must not clobber"
    );
}

#[test]
fn transcript_append_and_read() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let s = ws.create_session("P", "t", Provider::Claude).unwrap();
    assert!(ws.read_transcript(&s.id).unwrap().is_empty());

    let first = [TranscriptEntry::User { text: "hi".into() }];
    let second = [
        TranscriptEntry::Tool {
            name: "Read".into(),
            is_error: false,
        },
        TranscriptEntry::Assistant {
            text: "hello\nthere".into(),
        },
    ];
    ws.append_transcript(&s.id, &first).unwrap();
    ws.append_transcript(&s.id, &second).unwrap();

    let path = ws.session_dir(&s.id).unwrap().join("transcript.jsonl");
    let mut raw = fs::read_to_string(&path).unwrap();
    raw.push_str("garbage line\n");
    fs::write(&path, raw).unwrap();

    let all: Vec<_> = first.iter().chain(second.iter()).cloned().collect();
    assert_eq!(ws.read_transcript(&s.id).unwrap(), all);
}

#[test]
fn conversation_id_is_stored_and_old_sessions_still_load() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let s = ws.create_session("P", "t", Provider::Antigravity).unwrap();
    assert_eq!(s.conversation_id, None);
    let saved = ws.set_conversation_id(&s.id, "conv-1").unwrap();
    assert_eq!(saved.conversation_id.as_deref(), Some("conv-1"));
    assert_eq!(
        ws.session(&s.id).unwrap().conversation_id.as_deref(),
        Some("conv-1")
    );

    // A session.json written before this field existed.
    let path = ws.session_dir(&s.id).unwrap().join("session.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    json.as_object_mut().unwrap().remove("conversation_id");
    std::fs::write(&path, json.to_string()).unwrap();
    assert_eq!(ws.session(&s.id).unwrap().conversation_id, None);
}

#[test]
fn a_session_shows_its_database_and_keeps_it_through_other_changes() {
    let (ws, _d) = workspace();
    ws.create_project("Acme").unwrap();
    let s = ws.create_session("Acme", "Spec", Provider::Claude).unwrap();
    assert_eq!(s.database, None, "Auto until chosen");

    ws.set_database(&s.id, Some("specs_db_sales_demo")).unwrap();
    assert_eq!(
        ws.session(&s.id).unwrap().database.as_deref(),
        Some("specs_db_sales_demo")
    );
    // Other changes to the session do not lose it.
    ws.rename_session(&s.id, "Renamed").unwrap();
    let listed = &ws.list().unwrap()[0].sessions[0];
    assert_eq!(listed.database.as_deref(), Some("specs_db_sales_demo"));

    ws.set_database(&s.id, None).unwrap();
    assert_eq!(ws.session(&s.id).unwrap().database, None);
}

#[test]
fn a_new_session_starts_with_the_clients_latest_hosting() {
    let (ws, _d) = workspace();
    ws.create_project("Acme").unwrap();
    let first = ws
        .create_session("Acme", "First", Provider::Claude)
        .unwrap();
    assert_eq!(first.hosting, None, "nothing to go by yet");
    ws.set_hosting(&first.id, Some(Hosting::Online)).unwrap();
    sleep(Duration::from_millis(5));
    let second = ws
        .create_session("Acme", "Second", Provider::Claude)
        .unwrap();
    assert_eq!(second.hosting, Some(Hosting::Online));
    // The client moved to Odoo.sh: from then on, new sessions follow.
    sleep(Duration::from_millis(5));
    ws.set_hosting(&second.id, Some(Hosting::Sh)).unwrap();
    let third = ws
        .create_session("Acme", "Third", Provider::Claude)
        .unwrap();
    assert_eq!(third.hosting, Some(Hosting::Sh));
    // Old specs keep theirs.
    assert_eq!(
        ws.session(&first.id).unwrap().hosting,
        Some(Hosting::Online)
    );
}

#[test]
fn a_session_has_an_odoo_version_inherited_with_the_hosting() {
    let (ws, _d) = workspace();
    ws.create_project("Acme").unwrap();
    let first = ws
        .create_session("Acme", "First", Provider::Claude)
        .unwrap();
    ws.set_hosting(&first.id, Some(Hosting::Online)).unwrap();
    ws.set_version(&first.id, Some("saas-19.2")).unwrap();
    sleep(Duration::from_millis(5));
    let next = ws.create_session("Acme", "Next", Provider::Claude).unwrap();
    assert_eq!(
        (next.hosting, next.version.as_deref()),
        (Some(Hosting::Online), Some("saas-19.2"))
    );
    for bad in ["19", "saas-", "../19.0", "19.0; rm"] {
        assert!(ws.set_version(&first.id, Some(bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_session_belongs_to_the_project_it_was_moved_to() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    ws.create_project("Q").unwrap();
    let s = ws.create_session("P", "s", Provider::Claude).unwrap();
    assert_eq!(ws.project_of(&s.id).unwrap(), "P");
    ws.move_session(&s.id, "Q").unwrap();
    assert_eq!(ws.project_of(&s.id).unwrap(), "Q");
    ws.move_session(&s.id, "").unwrap();
    assert_eq!(ws.project_of(&s.id).unwrap(), "");
    let loose = ws.create_session("", "l", Provider::Claude).unwrap();
    assert_eq!(ws.project_of(&loose.id).unwrap(), "");
}

#[test]
fn a_project_that_cannot_be_fully_deleted_is_gone_and_says_what_is_left() {
    use std::os::unix::fs::PermissionsExt;
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let stuck = ws.create_session("P", "stuck", Provider::Claude).unwrap();
    let gone = ws.create_session("P", "gone", Provider::Claude).unwrap();
    let locked = ws.session_dir(&stuck.id).unwrap().join("screenshots");
    fs::write(locked.join("a.png"), "x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();

    let err = ws.delete_project("P").unwrap_err();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(format!("{err:#}").contains(&stuck.id), "{err:#}");
    assert!(ws.session(&gone.id).is_err(), "the others are deleted");
    assert!(
        ws.list().unwrap().iter().all(|p| p.name != "P"),
        "no half-deleted project in the list"
    );
}

#[test]
fn session_files_written_by_earlier_versions_load_and_keep_their_values() {
    let (ws, _d) = workspace();
    ws.create_project("P").unwrap();
    let s = ws.create_session("P", "t", Provider::Claude).unwrap();
    let path = ws.session_dir(&s.id).unwrap().join("session.json");
    let old = serde_json::json!({
        "id": s.id, "title": "Old", "provider": "antigravity",
        "created_at": 1, "updated_at": 2, "started": true,
        "conversation_id": "c1", "hosting": "sh", "version": "saas-18.2"
    });
    fs::write(&path, old.to_string()).unwrap();
    let meta = ws.list().unwrap()[0].sessions[0].clone();
    assert_eq!(meta.provider, Provider::Antigravity);
    assert_eq!(meta.hosting, Some(Hosting::Sh));
    ws.set_hosting(&s.id, Some(Hosting::Online)).unwrap();
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["provider"], "antigravity");
    assert_eq!(saved["hosting"], "online");
}

#[test]
fn renaming_a_project_keeps_its_sessions_including_moved_in_ones() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::new(dir.path().to_path_buf());
    ws.create_project("Acme").unwrap();
    let inside = ws
        .create_session("Acme", "Inside", Provider::Claude)
        .unwrap();
    let moved = ws.create_session("", "Moved in", Provider::Claude).unwrap();
    ws.move_session(&moved.id, "Acme").unwrap();

    ws.rename_project("Acme", "Acme Corp").unwrap();

    assert_eq!(ws.project_of(&inside.id).unwrap(), "Acme Corp");
    assert_eq!(ws.project_of(&moved.id).unwrap(), "Acme Corp");
    let names: Vec<String> = ws.list().unwrap().into_iter().map(|p| p.name).collect();
    assert!(names.contains(&"Acme Corp".to_string()) && !names.contains(&"Acme".to_string()));
    assert!(ws.rename_project("Acme Corp", "").is_err());
}

#[test]
fn renaming_a_project_to_an_existing_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::new(dir.path().to_path_buf());
    ws.create_project("Acme").unwrap();
    ws.create_project("Beta").unwrap();

    assert!(ws.rename_project("Acme", "Beta").is_err());
}
