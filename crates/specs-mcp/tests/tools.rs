//! The server driven by a real MCP client over an in-memory connection.

use std::fs;
use std::path::Path;

use rmcp::model::{CallToolRequestParams, CallToolResult, ClientConfig};
use rmcp::service::RunningService;
use rmcp::{ClientHandler, RoleClient, ServiceExt};
use serde_json::{json, Value};
use specs_mcp::{DiagramServer, SCENE_FILE};
use tempfile::TempDir;

#[derive(Clone, Default)]
struct Client;
impl ClientHandler for Client {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::default()
    }
}

const EMPTY: &str = r##"{"type":"excalidraw","version":2,"source":"x","elements":[],"appState":{"viewBackgroundColor":"#ffffff"},"files":{}}"##;

async fn connect(session: &Path) -> RunningService<RoleClient, Client> {
    let (server_io, client_io) = tokio::io::duplex(1 << 16);
    let server = DiagramServer::new(session);
    tokio::spawn(async move { server.serve(server_io).await.unwrap().waiting().await });
    Client.serve(client_io).await.unwrap()
}

fn session() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(SCENE_FILE), EMPTY).unwrap();
    fs::create_dir(dir.path().join("screenshots")).unwrap();
    dir
}

async fn call(
    client: &RunningService<RoleClient, Client>,
    tool: &str,
    args: Value,
) -> CallToolResult {
    let params = CallToolRequestParams::new(tool.to_string())
        .with_arguments(args.as_object().cloned().unwrap_or_default());
    // A crashed tool would otherwise leave the client waiting forever.
    tokio::time::timeout(std::time::Duration::from_secs(10), client.call_tool(params))
        .await
        .unwrap_or_else(|_| panic!("{tool} did not answer within 10s"))
        .unwrap()
}

fn text(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|c| c.as_text())
        .map(|t| t.text.clone())
        .collect()
}

fn is_error(result: &CallToolResult) -> bool {
    result.is_error == Some(true)
}

fn scene(dir: &TempDir) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.path().join(SCENE_FILE)).unwrap()).unwrap()
}

/// The id quoted in a tool answer like `Added box abc123.`
fn id_in(answer: &str) -> String {
    answer
        .split_whitespace()
        .nth(2)
        .unwrap()
        .trim_end_matches('.')
        .to_string()
}

#[tokio::test]
async fn offers_the_diagram_tools() {
    let dir = session();
    let client = connect(dir.path()).await;
    let mut names: Vec<String> = client
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "diagram_add_arrow",
            "diagram_add_box",
            "diagram_add_frame",
            "diagram_add_highlight",
            "diagram_add_image",
            "diagram_add_pointer",
            "diagram_add_text",
            "diagram_delete",
            "diagram_move",
            "diagram_set_text",
            "diagram_summary",
            "odoo_model",
            "odoo_screenshots",
            "odoo_views",
            "odoo_where_used",
            "spec_build",
        ]
    );
}

#[tokio::test]
async fn builds_a_diagram_on_disk() {
    let dir = session();
    let client = connect(dir.path()).await;
    let a = call(
        &client,
        "diagram_add_box",
        json!({"label": "Sales order", "color": "blue"}),
    )
    .await;
    assert!(!is_error(&a), "{}", text(&a));
    let b = call(&client, "diagram_add_box", json!({"label": "Delivery"})).await;
    let arrow = call(
        &client,
        "diagram_add_arrow",
        json!({"from_id": id_in(&text(&a)), "to_id": id_in(&text(&b)), "label": "plans"}),
    )
    .await;
    assert!(!is_error(&arrow), "{}", text(&arrow));

    let kinds: Vec<String> = scene(&dir)["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(kinds.iter().filter(|k| *k == "rectangle").count(), 2);
    assert_eq!(kinds.iter().filter(|k| *k == "arrow").count(), 1);

    let summary = text(&call(&client, "diagram_summary", json!({})).await);
    let listed: Vec<Value> = serde_json::from_str(&summary).unwrap();
    assert!(listed.iter().any(|e| e["text"] == "Sales order"));
    assert!(listed
        .iter()
        .any(|e| e["kind"] == "arrow" && e["text"] == "plans"));
}

#[tokio::test]
async fn text_frames_moves_and_deletes() {
    let dir = session();
    let client = connect(dir.path()).await;
    let frame = id_in(&text(
        &call(
            &client,
            "diagram_add_frame",
            json!({"name": "Form", "width": 600, "height": 400}),
        )
        .await,
    ));
    let boxed = id_in(&text(
        &call(
            &client,
            "diagram_add_box",
            json!({"label": "Field", "x": 20, "y": 20, "frame_id": frame}),
        )
        .await,
    ));
    let title = id_in(&text(
        &call(
            &client,
            "diagram_add_text",
            json!({"text": "Title", "font_size": 32}),
        )
        .await,
    ));
    assert!(!is_error(
        &call(
            &client,
            "diagram_set_text",
            json!({"id": boxed, "text": "Delivery window"})
        )
        .await
    ));
    assert!(!is_error(
        &call(
            &client,
            "diagram_move",
            json!({"id": title, "x": 0, "y": -80})
        )
        .await
    ));
    let deleted = call(&client, "diagram_delete", json!({"ids": [title]})).await;
    assert!(text(&deleted).contains("1"), "{}", text(&deleted));

    let summary: Vec<Value> =
        serde_json::from_str(&text(&call(&client, "diagram_summary", json!({})).await)).unwrap();
    assert_eq!(summary.len(), 2);
    assert!(summary
        .iter()
        .any(|e| e["text"] == "Delivery window" && e["frame"] == frame.as_str()));
}

#[tokio::test]
async fn images_come_from_the_session_folder_only() {
    let dir = session();
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    png.extend(b"IHDR");
    png.extend(800u32.to_be_bytes());
    png.extend(600u32.to_be_bytes());
    png.extend([8, 6, 0, 0, 0]);
    fs::write(dir.path().join("screenshots/form.png"), &png).unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    fs::write(outside.path(), &png).unwrap();
    let client = connect(dir.path()).await;

    let ok = call(
        &client,
        "diagram_add_image",
        json!({"path": "screenshots/form.png", "width": 400}),
    )
    .await;
    assert!(!is_error(&ok), "{}", text(&ok));
    assert_eq!(scene(&dir)["files"].as_object().unwrap().len(), 1);

    for path in [
        outside.path().to_str().unwrap(),
        "../outside.png",
        "screenshots/missing.png",
    ] {
        let refused = call(&client, "diagram_add_image", json!({ "path": path })).await;
        assert!(is_error(&refused), "accepted {path}");
    }
}

#[tokio::test]
async fn mistakes_come_back_as_tool_errors_the_assistant_can_read() {
    let dir = session();
    let client = connect(dir.path()).await;
    let bad_color = call(
        &client,
        "diagram_add_box",
        json!({"label": "x", "color": "chartreuse"}),
    )
    .await;
    assert!(is_error(&bad_color));
    assert!(
        text(&bad_color).contains("blue"),
        "lists valid colours: {}",
        text(&bad_color)
    );
    let missing = call(
        &client,
        "diagram_add_arrow",
        json!({"from_id": "nope", "to_id": "nope2"}),
    )
    .await;
    assert!(is_error(&missing) && text(&missing).contains("nope"));
    assert_eq!(
        scene(&dir)["elements"],
        json!([]),
        "failed calls change nothing"
    );
}

#[tokio::test]
async fn a_missing_diagram_file_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let client = connect(dir.path()).await;
    let result = call(&client, "diagram_summary", json!({})).await;
    assert!(is_error(&result));
}

#[tokio::test]
async fn escaped_line_breaks_become_real_ones() {
    let dir = session();
    let client = connect(dir.path()).await;
    // The assistant sometimes sends a backslash and an "n" instead of a line break.
    let boxed = call(
        &client,
        "diagram_add_box",
        json!({"label": "Quotation\\n(status: draft)"}),
    )
    .await;
    let note = call(&client, "diagram_add_text", json!({"text": "a\\nb"})).await;
    assert!(!is_error(&boxed) && !is_error(&note));
    let texts: Vec<String> = scene(&dir)["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["originalText"].as_str().map(String::from))
        .collect();
    assert_eq!(texts, ["Quotation\n(status: draft)", "a\nb"]);
}

#[tokio::test]
async fn screenshots_need_the_runtime() {
    let dir = session();
    let client = connect(dir.path()).await;
    let result = call(
        &client,
        "odoo_screenshots",
        json!({"version": "19.0", "modules": [], "pages": [{"page": "/odoo", "name": "home"}]}),
    )
    .await;
    assert!(is_error(&result));
    assert!(text(&result).contains("runtime"), "{}", text(&result));
}

#[tokio::test]
async fn box_answers_tell_the_real_size() {
    let dir = session();
    let client = connect(dir.path()).await;
    let answer = text(
        &call(
            &client,
            "diagram_add_box",
            json!({"label": "Confirm", "width": 120, "height": 40}),
        )
        .await,
    );
    assert!(answer.ends_with("(120x40)."), "{answer}");
}

/// A 1000x500 screenshot in the session folder, placed at half size; returns its id.
async fn screenshot_on_scene(dir: &TempDir, client: &RunningService<RoleClient, Client>) -> String {
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    png.extend(b"IHDR");
    png.extend(1000u32.to_be_bytes());
    png.extend(500u32.to_be_bytes());
    png.extend([8, 6, 0, 0, 0]);
    fs::write(dir.path().join("screenshots/form.png"), &png).unwrap();
    let added = call(
        client,
        "diagram_add_image",
        json!({"path": "screenshots/form.png", "x": 0, "y": 0, "width": 500}),
    )
    .await;
    id_in(&text(&added))
}

fn element(dir: &TempDir, id: &str) -> Value {
    scene(dir)["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
        .unwrap()
}

#[tokio::test]
async fn annotations_point_at_spots_on_a_screenshot() {
    let dir = session();
    let client = connect(dir.path()).await;
    let shot = screenshot_on_scene(&dir, &client).await;

    let note = call(
        &client,
        "diagram_add_text",
        json!({"text": "New field", "x": 600, "y": 0, "color": "red"}),
    )
    .await;
    let note = id_in(&text(&note));
    assert_eq!(element(&dir, &note)["strokeColor"], "#e03131");

    let pointer = call(
        &client,
        "diagram_add_pointer",
        json!({"from_id": note, "image_id": shot, "x": 400, "y": 100}),
    )
    .await;
    assert!(!is_error(&pointer), "{}", text(&pointer));
    let a = element(&dir, &id_in(&text(&pointer)));
    let tip = a["points"].as_array().unwrap().last().unwrap().clone();
    // Pixel (400, 100) of the PNG is shown at (200, 50) on the half-size image.
    assert_eq!(a["x"].as_f64().unwrap() + tip[0].as_f64().unwrap(), 200.0);
    assert_eq!(a["y"].as_f64().unwrap() + tip[1].as_f64().unwrap(), 50.0);

    let highlight = call(
        &client,
        "diagram_add_highlight",
        json!({"image_id": shot, "x": 200, "y": 100, "width": 300, "height": 50}),
    )
    .await;
    assert!(!is_error(&highlight), "{}", text(&highlight));
    let h = element(&dir, &id_in(&text(&highlight)));
    assert_eq!(
        (h["x"].as_f64(), h["width"].as_f64()),
        (Some(100.0), Some(150.0))
    );
    assert_eq!(h["backgroundColor"], "transparent");
}

#[tokio::test]
async fn annotation_mistakes_are_readable() {
    let dir = session();
    let client = connect(dir.path()).await;
    let bad = call(
        &client,
        "diagram_add_pointer",
        json!({"from_id": "nope", "x": 1, "y": 1}),
    )
    .await;
    assert!(is_error(&bad));
    assert!(text(&bad).contains("nope"), "{}", text(&bad));
    let colour = call(
        &client,
        "diagram_add_text",
        json!({"text": "x", "color": "pink"}),
    )
    .await;
    assert!(
        text(&colour).contains("Unknown colour"),
        "{}",
        text(&colour)
    );
}

/// The spec-writing skill names tools; each must exist, or the assistant is told to
/// call something that is not there.
#[tokio::test]
async fn every_tool_the_spec_skill_names_exists() {
    let skill = include_str!("../../specs-core/src/claude/spec_skill.md");
    let dir = session();
    let client = connect(dir.path()).await;
    let offered: Vec<String> = client
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    let named: std::collections::BTreeSet<&str> = skill
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| {
            w.starts_with("diagram_") || w.starts_with("odoo_") || w.starts_with("spec_build")
        })
        .collect();
    assert!(
        named.len() >= 5,
        "the skill should name the tools: {named:?}"
    );
    for tool in named {
        assert!(
            offered.iter().any(|t| t == tool),
            "the skill names unknown tool {tool}"
        );
    }
}

/// A new field is "written into" the screenshot where it will appear (a mockup label).
#[tokio::test]
async fn text_can_be_placed_on_a_screenshot_in_its_own_pixels() {
    let dir = session();
    let client = connect(dir.path()).await;
    let shot = screenshot_on_scene(&dir, &client).await;
    let label = call(
        &client,
        "diagram_add_text",
        json!({"text": "Delivery Window", "image_id": shot, "x": 400, "y": 100, "font_size": 16}),
    )
    .await;
    assert!(!is_error(&label), "{}", text(&label));
    let e = element(&dir, &id_in(&text(&label)));
    // Pixel (400, 100) of the PNG is shown at (200, 50) on the half-size image.
    assert_eq!(
        (e["x"].as_f64(), e["y"].as_f64()),
        (Some(200.0), Some(50.0))
    );
}

/// The assistant learns about an overlap the moment it makes one, and can fix it.
#[tokio::test]
async fn answers_warn_about_overlaps() {
    let dir = session();
    let client = connect(dir.path()).await;
    let title = call(
        &client,
        "diagram_add_text",
        json!({"text": "Title", "x": 0, "y": 0, "font_size": 36}),
    )
    .await;
    let title = id_in(&text(&title));
    let clean = call(
        &client,
        "diagram_add_box",
        json!({"label": "Far away", "x": 0, "y": 500}),
    )
    .await;
    assert!(!text(&clean).contains("overlaps"), "{}", text(&clean));
    let boxed = call(
        &client,
        "diagram_add_box",
        json!({"label": "Mockup", "x": 10, "y": 5}),
    )
    .await;
    let answer = text(&boxed);
    assert!(
        answer.contains("overlaps") && answer.contains(&title),
        "{answer}"
    );
    // Moving it away clears the warning.
    let moved = call(
        &client,
        "diagram_move",
        json!({"id": id_in(&answer), "x": 600, "y": 0}),
    )
    .await;
    assert!(!text(&moved).contains("overlaps"), "{}", text(&moved));
}

/// A screenshot with its map of what is on it, as odoo_screenshots saves them.
async fn mapped_screenshot(dir: &TempDir, client: &RunningService<RoleClient, Client>) -> String {
    let image = screenshot_on_scene(dir, client).await; // 1000x500 PNG shown at 500 wide
    fs::write(
        dir.path().join("screenshots/form.json"),
        json!([
            {"kind": "label", "name": "validity_date", "text": "Expiration", "x": 470, "y": 240, "w": 80, "h": 20},
            {"kind": "field", "name": "validity_date", "text": "Dec 17", "x": 590, "y": 236, "w": 300, "h": 24},
        ])
        .to_string(),
    )
    .unwrap();
    image
}

#[tokio::test]
async fn annotations_can_target_what_is_on_the_screenshot_by_name() {
    let dir = session();
    let client = connect(dir.path()).await;
    let shot = mapped_screenshot(&dir, &client).await;

    // Outline: the field's box, a little padded, scaled to the half-size image.
    let h = call(
        &client,
        "diagram_add_highlight",
        json!({"image_id": shot, "anchor": "validity_date"}),
    )
    .await;
    assert!(!is_error(&h), "{}", text(&h));
    let h = element(&dir, &id_in(&text(&h)));
    assert_eq!(
        (h["x"].as_f64(), h["y"].as_f64()),
        (Some(293.0), Some(116.0))
    );
    assert_eq!(
        (h["width"].as_f64(), h["height"].as_f64()),
        (Some(154.0), Some(16.0))
    );

    // A new field's label goes just below an existing one.
    let t = call(
        &client,
        "diagram_add_text",
        json!({"text": "Delivery Window", "image_id": shot, "anchor": "label:validity_date", "place": "below", "font_size": 16}),
    )
    .await;
    assert!(!is_error(&t), "{}", text(&t));
    let t = element(&dir, &id_in(&text(&t)));
    assert_eq!(
        (t["x"].as_f64(), t["y"].as_f64()),
        (Some(235.0), Some(134.0))
    );

    // A pointer's tip lands on the right edge of the field, half way down.
    let note = call(
        &client,
        "diagram_add_text",
        json!({"text": "note", "x": 700, "y": 0, "color": "red"}),
    )
    .await;
    let p = call(
        &client,
        "diagram_add_pointer",
        json!({"from_id": id_in(&text(&note)), "image_id": shot, "anchor": "validity_date"}),
    )
    .await;
    assert!(!is_error(&p), "{}", text(&p));
    let a = element(&dir, &id_in(&text(&p)));
    let tip = a["points"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(a["x"].as_f64().unwrap() + tip[0].as_f64().unwrap(), 445.0);
    assert_eq!(a["y"].as_f64().unwrap() + tip[1].as_f64().unwrap(), 124.0);
}

#[tokio::test]
async fn an_unknown_anchor_says_what_can_be_targeted() {
    let dir = session();
    let client = connect(dir.path()).await;
    let shot = mapped_screenshot(&dir, &client).await;
    let r = call(
        &client,
        "diagram_add_highlight",
        json!({"image_id": shot, "anchor": "partner_id"}),
    )
    .await;
    assert!(is_error(&r));
    assert!(text(&r).contains("field:validity_date"), "{}", text(&r));
    let r = call(
        &client,
        "diagram_add_highlight",
        json!({"anchor": "validity_date"}),
    )
    .await;
    assert!(is_error(&r));
    assert!(text(&r).contains("image_id"), "{}", text(&r));
}

#[tokio::test]
async fn spec_build_lays_out_a_plan_in_one_call() {
    let dir = session();
    let client = connect(dir.path()).await;
    let plan = json!({
        "title": "Approval matrix", "need": "Expenses go through department and finance approval.",
        "context": ["Odoo.sh 19.0"], "version": "19.0",
        "sections": [{"title": "Expense flow", "text": ["1. Draft", "2. Dept review"]}],
        "tests": ["Employee: submits -> Dept review"]
    });
    let result = call(&client, "spec_build", plan.clone()).await;
    assert!(!is_error(&result), "{}", text(&result));
    assert!(text(&result).contains("Built the spec"));
    let count = |d: &Value| {
        d["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["isDeleted"] != true)
            .count()
    };
    let first = count(&scene(&dir));
    assert!(first >= 5);
    // Sent again: replaced, not added twice.
    call(&client, "spec_build", plan).await;
    assert_eq!(count(&scene(&dir)), first);
}

#[tokio::test]
async fn spec_build_with_screens_needs_the_local_odoo() {
    let dir = session();
    let client = connect(dir.path()).await;
    let result = call(
        &client,
        "spec_build",
        json!({
            "title": "T", "need": "N", "version": "19.0",
            "sections": [{"title": "S", "screens": [{"name": "form", "page": "/odoo/sales"}]}]
        }),
    )
    .await;
    assert!(is_error(&result));
    assert!(text(&result).contains("not available"), "{}", text(&result));
}

#[tokio::test]
async fn another_plan_s_warnings_are_still_to_be_fixed() {
    let dir = session();
    let client = connect(dir.path()).await;
    let plan = |title: &str| {
        json!({
            "title": title, "need": "Expenses go through approval.", "version": "19.0",
            "sections": [{"title": "Flow", "text": ["Blocked when self.amount() is high"]}],
        })
    };
    let first = text(&call(&client, "spec_build", plan("Approval matrix")).await);
    assert!(first.contains("Fix these"), "{first}");
    let again = text(&call(&client, "spec_build", plan("Approval matrix")).await);
    assert!(again.contains("no need to build again"), "{again}");
    let other = text(&call(&client, "spec_build", plan("Delivery deadline")).await);
    assert!(other.contains("Fix these"), "{other}");
}

#[tokio::test]
async fn screenshots_with_the_same_file_name_are_refused() {
    let dir = session();
    let client = connect(dir.path()).await;
    let r = call(
        &client,
        "odoo_screenshots",
        json!({"version": "19.0", "modules": [], "pages": [
            {"page": "/odoo/sales", "name": "Quotation form"},
            {"page": "/odoo/sales/1", "name": "quotation_form"}
        ]}),
    )
    .await;
    assert!(is_error(&r));
    assert!(text(&r).contains("same file name"), "{}", text(&r));
}
