//! The spec builder: a plan in, a laid-out diagram out, with nothing overlapping.

use std::collections::HashMap;

use excalidraw::Scene;
use serde_json::{json, Value};
use specs_mcp::browser::{Element, ShotProblem};
use specs_mcp::plan::{build, validate, ShotData, SpecPlan, TAG};

const EMPTY: &str = r##"{"type":"excalidraw","version":2,"source":"x","elements":[],"appState":{"viewBackgroundColor":"#ffffff"},"files":{}}"##;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    bytes.extend(b"IHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0]);
    bytes
}

fn el(kind: &str, name: &str, text: &str, x: f64, y: f64, w: f64, h: f64) -> Element {
    serde_json::from_value(
        json!({"kind": kind, "name": name, "text": text, "x": x, "y": y, "w": w, "h": h}),
    )
    .unwrap()
}

/// A quotation form 1440x900: Expiration label and field, and a Confirm button.
fn quotation() -> ShotData {
    ShotData {
        path: "screenshots/quotation.png".into(),
        png: png(1440, 900),
        problems: Vec::new(),
        map: vec![
            el(
                "label",
                "validity_date",
                "Expiration",
                100.0,
                300.0,
                120.0,
                24.0,
            ),
            el(
                "field",
                "validity_date",
                "12/31/2026",
                300.0,
                300.0,
                200.0,
                24.0,
            ),
            el(
                "button",
                "action_confirm",
                "Confirm",
                40.0,
                120.0,
                90.0,
                30.0,
            ),
            el(
                "label",
                "x_delivery_deadline",
                "Delivery Deadline",
                100.0,
                340.0,
                140.0,
                24.0,
            ),
            el(
                "field",
                "x_delivery_deadline",
                "12/20/2026",
                300.0,
                340.0,
                200.0,
                24.0,
            ),
        ],
    }
}

fn shots(names: &[&str]) -> HashMap<String, ShotData> {
    names.iter().map(|n| (n.to_string(), quotation())).collect()
}

fn plan(v: Value) -> SpecPlan {
    serde_json::from_value(v).unwrap()
}

fn sample() -> SpecPlan {
    plan(json!({
        "title": "Delivery deadline on quotations",
        "need": "Sales want to promise a delivery date on each quotation.",
        "context": ["Customers ask for a date before they sign."],
        "version": "19.0",
        "modules": ["sale_management"],
        "sections": [
            {"title": "Sales > Orders > Quotation",
             "text": ["1. The salesperson fills the quotation", "2. Confirms it"],
             "screens": [{"name": "today", "page": "/odoo/sales/3", "model": "sale.order", "caption": "CURRENT",
                          "notes": [{"lines": ["Confirm is allowed", "without a date"], "anchor": "button:action_confirm"}]}]},
            {"title": "Quotation form",
             "screens": [{"name": "expected", "page": "/odoo/sales/3", "model": "sale.order",
                          "new_fields": [{"near": "validity_date", "label": "Delivery Deadline", "value": "12/20/2026",
                                          "technical": "x_delivery_deadline", "type": "date"}],
                          "notes": [{"lines": ["Blocked if the", "deadline is empty"], "anchor": "button:action_confirm"},
                                    {"lines": ["Copied to the delivery"]}]}]}
        ],
        "links": [{"from": "today", "to": "expected", "label": "becomes"}],
        "tests": ["Salesperson: confirms without a deadline -> blocked", "Manager: sets a deadline -> confirmed"]
    }))
}

fn live(scene: &Scene) -> Vec<Value> {
    let doc: Value = serde_json::from_str(&scene.to_json()).unwrap();
    doc["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["isDeleted"] != true)
        .cloned()
        .collect()
}

fn texts(scene: &Scene) -> Vec<String> {
    live(scene)
        .iter()
        .filter(|e| e["type"] == "text")
        .map(|e| e["text"].as_str().unwrap().to_string())
        .collect()
}

fn find_text<'a>(all: &'a [Value], starts: &str) -> &'a Value {
    all.iter()
        .find(|e| e["type"] == "text" && e["text"].as_str().unwrap().starts_with(starts))
        .unwrap_or_else(|| panic!("no text starting with {starts}"))
}

#[test]
fn builds_the_whole_spec_in_one_go_without_overlaps() {
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let t = texts(&scene);
    for want in [
        "Delivery deadline on quotations",
        "1. Sales > Orders > Quotation",
        "2. Quotation form",
        "Model: sale.order",
        "CURRENT",
        "Test cases",
    ] {
        assert!(t.iter().any(|x| x == want), "missing {want} in {t:?}");
    }
    assert!(t
        .iter()
        .any(|x| x.contains("[ ] 1. Salesperson") && x.contains("[ ] 2. Manager")));
    assert!(t
        .iter()
        .any(|x| x.starts_with("[NEW] Delivery Deadline (x_delivery_deadline)")));
    // Nothing is written over the screenshot: a field not prototyped is pointed at.
    assert!(!t
        .iter()
        .any(|x| x == "Delivery Deadline" || x == "12/20/2026"));
    // Every readable text stands alone.
    for e in live(&scene)
        .iter()
        .filter(|e| e["type"] == "text" && e["containerId"].is_null())
    {
        let id = e["id"].as_str().unwrap();
        assert!(
            scene.overlapping(id).is_empty(),
            "{} overlaps {:?}",
            e["text"],
            scene.overlapping(id)
        );
    }
}

#[test]
fn each_requirement_gets_a_plain_frame_stacked_top_to_bottom() {
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    let all = live(&scene);
    let first = find_text(&all, "1. ")["y"].as_f64().unwrap();
    let second = find_text(&all, "2. ")["y"].as_f64().unwrap();
    let tests = find_text(&all, "Test cases")["y"].as_f64().unwrap();
    assert!(first < second && second < tests);
    // A frame is an outline only: no fill, no tint.
    let frames: Vec<&Value> = all
        .iter()
        .filter(|e| e["type"] == "rectangle" && e["customData"]["frame"] == true)
        .collect();
    assert_eq!(frames.len(), 2);
    for f in &frames {
        assert_eq!(f["backgroundColor"], "transparent");
        assert_ne!(f["strokeColor"], "#e03131");
    }
    let p = frames
        .iter()
        .find(|p| p["y"].as_f64().unwrap() < first)
        .unwrap();
    assert!(p["y"].as_f64().unwrap() + p["height"].as_f64().unwrap() < second);
}

#[test]
fn a_header_button_gets_its_note_above_the_screenshot() {
    // Confirm is at the top of the screen: its note sits above, over the button, with
    // a short arrow straight down; nothing crosses the screenshot.
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    let all = live(&scene);
    let image = all.iter().find(|e| e["type"] == "image").unwrap();
    let (ix, iy, iw) = (
        image["x"].as_f64().unwrap(),
        image["y"].as_f64().unwrap(),
        image["width"].as_f64().unwrap(),
    );
    let note = find_text(&all, "Confirm is allowed");
    let (nx, ny) = (note["x"].as_f64().unwrap(), note["y"].as_f64().unwrap());
    assert!(
        ny + note["height"].as_f64().unwrap() < iy,
        "note above the screenshot"
    );
    // Confirm is at x 20..120 of 1440 px: the note starts near the left edge.
    assert!(nx < ix + iw / 3.0, "over the button");
    assert_eq!(image["customData"]["source"], "screenshots/quotation.png");
    assert!(all
        .iter()
        .any(|e| e["type"] == "rectangle" && e["opacity"] == 100));
}

#[test]
fn links_are_red_dashed_arrows_between_screens() {
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    let all = live(&scene);
    let dashed: Vec<&Value> = all
        .iter()
        .filter(|e| e["type"] == "arrow" && e["strokeStyle"] == "dashed")
        .collect();
    assert_eq!(dashed.len(), 1);
    assert_eq!(dashed[0]["strokeColor"], "#e03131");
}

#[test]
fn horizontal_requirements_put_screens_in_a_row() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "Current vs expected", "horizontal": true,
            "screens": [{"name": "a", "page": "/odoo", "caption": "CURRENT"},
                        {"name": "b", "page": "/odoo", "caption": "EXPECTED"}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &p, &shots(&["a", "b"])).unwrap();
    let images: Vec<Value> = live(&scene)
        .into_iter()
        .filter(|e| e["type"] == "image")
        .collect();
    assert_eq!(images[0]["y"], images[1]["y"]);
    assert!(images[1]["x"].as_f64().unwrap() > images[0]["x"].as_f64().unwrap() + 700.0);
}

#[test]
fn a_new_plan_replaces_the_last_build_but_keeps_hand_made_elements() {
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    let mine = scene.add_text("my own note", Default::default(), None, None);
    let before = scene.tagged(TAG).len();
    build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    assert_eq!(scene.tagged(TAG).len(), before, "no duplicates");
    assert!(texts(&scene).contains(&"my own note".to_string()));
    assert!(!scene.tagged(TAG).contains(&mine));
}

#[test]
fn an_unknown_anchor_is_a_warning_and_the_note_is_still_written() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "S", "screens": [{"name": "a", "page": "/odoo",
            "notes": [{"lines": ["about nothing"], "anchor": "button:does_not_exist"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["a"])).unwrap();
    assert_eq!(report.warnings.len(), 1);
    assert!(
        report.warnings[0].contains("does_not_exist"),
        "{:?}",
        report.warnings
    );
    assert!(texts(&scene).contains(&"about nothing".to_string()));
}

#[test]
fn plan_mistakes_are_explained() {
    let dup = plan(json!({"title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "S", "screens": [{"name": "a", "page": "/x"}, {"name": "a", "page": "/y"}]}]}));
    assert!(validate(&dup).unwrap_err().to_string().contains("unique"));
    let link = plan(json!({"title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "S", "screens": [{"name": "a", "page": "/x"}]}],
        "links": [{"from": "a", "to": "zz"}]}));
    assert!(validate(&link).unwrap_err().to_string().contains("zz"));
    let long = plan(json!({"title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "S", "screens": [{"name": "a", "page": "/x",
            "notes": [{"lines": ["1", "2", "3", "4", "5", "6", "7", "8", "9"]}]}]}]}));
    assert!(validate(&long).unwrap_err().to_string().contains("5 lines"));
    let code = plan(json!({"title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "S", "text": ["Then record.action_cancel()"]}]}));
    // Code-like wording does not block the build: it is built, with a note to fix.
    assert!(validate(&code).is_ok());
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &code, &shots(&[])).unwrap();
    assert!(
        report.warnings.iter().any(|w| w.contains("business words")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn a_prototyped_field_is_outlined_where_it_really_is() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "prototype": {"fields": [{"model": "sale.order", "name": "x_delivery_deadline", "label": "Delivery Deadline",
                                  "type": "date", "after": "validity_date"}]},
        "sections": [{"title": "S", "screens": [{"name": "a", "page": "/odoo/sales/3",
            "new_fields": [{"near": "validity_date", "label": "Delivery Deadline", "value": "12/20/2026",
                            "technical": "x_delivery_deadline", "type": "date"}]}]}]
    }));
    let mut shot = quotation();
    shot.map.push(el(
        "label",
        "x_delivery_deadline",
        "Delivery Deadline",
        100.0,
        340.0,
        150.0,
        24.0,
    ));
    shot.map.push(el(
        "field",
        "x_delivery_deadline",
        "",
        300.0,
        340.0,
        200.0,
        24.0,
    ));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &HashMap::from([("a".to_string(), shot)])).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let t = texts(&scene);
    assert!(
        !t.contains(&"Delivery Deadline".to_string()),
        "no fake label: the real one is on the screen"
    );
    assert!(t
        .iter()
        .any(|x| x.starts_with("[NEW] Delivery Deadline (x_delivery_deadline)")));
    let all = live(&scene);
    assert!(all
        .iter()
        .any(|e| e["type"] == "rectangle" && e["strokeColor"] == "#e03131" && e["opacity"] == 100));
}

#[test]
fn a_prototype_page_must_name_a_new_model() {
    let p = plan(json!({"title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "S", "screens": [{"name": "a", "page": "model:x_matrix"}]}]}));
    assert!(validate(&p).unwrap_err().to_string().contains("x_matrix"));
}

#[test]
fn notes_follow_the_order_of_what_they_point_at_so_arrows_do_not_cross() {
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    let all = live(&scene);
    // Confirm (y 120) is above Expiration (y 300) on the screenshot.
    let button = find_text(&all, "Blocked if the")["y"].as_f64().unwrap();
    let field = find_text(&all, "[NEW] Delivery Deadline")["y"]
        .as_f64()
        .unwrap();
    assert!(
        button < field,
        "button note {button} should be above field note {field}"
    );
}

#[test]
fn a_single_requirement_needs_no_frame() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "Revise a quotation", "text": ["1. Click", "2. A copy opens"],
            "screens": [{"name": "a", "page": "/odoo/sales/3"}, {"name": "b", "page": "/odoo/sales"}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &p, &shots(&["a", "b"])).unwrap();
    assert!(!live(&scene)
        .iter()
        .any(|e| e["customData"]["frame"] == true));
}

#[test]
fn a_long_note_pushes_the_next_screen_of_a_row_to_the_right() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "Both PDFs", "horizontal": true,
            "screens": [{"name": "a", "page": "/odoo", "notes": [{"lines": [
                "A rather long note line that is much wider than the usual notes column is"]}]},
                        {"name": "b", "page": "/odoo"}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["a", "b"])).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let all = live(&scene);
    let note = find_text(&all, "A rather long");
    let note_right = note["x"].as_f64().unwrap() + note["width"].as_f64().unwrap();
    let second = all.iter().filter(|e| e["type"] == "image").nth(1).unwrap();
    assert!(second["x"].as_f64().unwrap() > note_right);
}

#[test]
fn new_fields_left_out_of_the_prototype_are_prototyped_for_real() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "Limit", "screens": [{"name": "team", "page": "/odoo/action-sales_team.crm_team_action_config/1",
            "model": "crm.team",
            "new_fields": [
                {"near": "user_id", "label": "Max. Discount (%)", "technical": "max_discount", "type": "float"},
                {"near": "user_id", "label": "Approver", "technical": "x_approver_id", "type": "many2one (res.users)"},
                {"near": "user_id", "label": "Lines", "technical": "line_ids", "type": "one2many"}]}]}]
    }));
    specs_mcp::plan::auto_prototype(&mut p);
    let fields = &p.prototype.as_ref().unwrap().fields;
    let names: Vec<_> = fields
        .iter()
        .map(|f| {
            (
                f.name.as_str(),
                f.field_type.as_str(),
                f.relation.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("x_max_discount", "float", None),
            ("x_approver_id", "many2one", Some("res.users"))
        ],
        "a one2many cannot be made as data: it keeps its note"
    );
    assert!(fields
        .iter()
        .all(|f| f.model == "crm.team" && f.after.as_deref() == Some("user_id")));
}

#[test]
fn a_new_field_missing_from_its_screenshot_stops_the_build() {
    // Never outline something else in its place: the AI must fix the prototype.
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1",
            "new_fields": [{"near": "validity_date", "label": "Deadline", "value": "12/20", "technical": "x_deadline", "type": "date"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let e = build(&mut scene, &p, &shots(&["a"]))
        .unwrap_err()
        .to_string();
    assert!(e.contains("\"Deadline\" is not on the screenshot"), "{e}");
}

#[test]
fn a_new_button_is_prototyped_and_must_be_on_its_screenshot() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "model": "sale.order",
            "new_buttons": [{"label": "Ask Approval", "after": "action_confirm", "invisible": "unless in Draft"}]}]}]
    }));
    specs_mcp::plan::auto_prototype(&mut p);
    let b = &p.prototype.as_ref().unwrap().buttons;
    assert_eq!(b.len(), 1);
    assert_eq!(
        (b[0].model.as_str(), b[0].label.as_str()),
        ("sale.order", "Ask Approval")
    );
    let mut scene = Scene::parse(EMPTY).unwrap();
    let e = build(&mut scene, &p, &shots(&["a"]))
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("\"Ask Approval\" is not on the screenshot"),
        "{e}"
    );
    let mut shot = quotation();
    shot.map
        .push(el("button", "42", "Ask Approval", 140.0, 120.0, 90.0, 30.0));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = texts(&scene);
    assert!(
        all.iter()
            .any(|t| t == "[NEW] Button \"Ask Approval\"\ninvisible unless in Draft"),
        "{all:?}"
    );
}

#[test]
fn notes_always_get_arrows_never_numbers() {
    // Three things on the same line (e.g. header buttons): each note still gets its
    // own arrow, as in the reference specs; numbered markers are never used.
    let mut shot = quotation();
    shot.map
        .push(el("button", "action_a", "Ask", 140.0, 120.0, 60.0, 30.0));
    shot.map
        .push(el("button", "action_b", "Reject", 210.0, 120.0, 60.0, 30.0));
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": [
            {"lines": ["Confirm hidden while waiting"], "anchor": "action_confirm"},
            {"lines": ["New: Ask Approval"], "anchor": "action_a"},
            {"lines": ["New: Reject"], "anchor": "action_b"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = texts(&scene);
    assert!(
        !all.iter().any(|t| t.starts_with("1. Confirm") || t == "1"),
        "{all:?}"
    );
    let arrows = live(&scene).iter().filter(|e| e["type"] == "arrow").count();
    assert_eq!(arrows, 3, "one arrow per note");
}

fn stroke_of<'a>(all: &'a [Value], starts: &str) -> &'a str {
    find_text(all, starts)["strokeColor"].as_str().unwrap()
}

#[test]
fn each_element_gets_its_own_colour_and_conditions_are_orange() {
    // Colours carry no meaning: neighbours differ, and a note shares its colour with
    // the outline of what it points at.
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "Approve", "note": "NOTE: only when an approver is set",
            "screens": [{"name": "a", "page": "/odoo/sales/1", "condition": "IF APPROVED", "notes": [
                {"lines": ["New: Expiration rule"], "anchor": "validity_date"},
                {"lines": ["User clicks Confirm"], "anchor": "action_confirm"}]},
              {"name": "b", "page": "/odoo/sales/1", "notes": [
                {"lines": ["Status becomes Ready"], "anchor": "validity_date"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &p, &shots(&["a", "b"])).unwrap();
    let all = live(&scene);
    let a = stroke_of(&all, "New: Expiration");
    let b = stroke_of(&all, "User clicks");
    assert_ne!(a, b, "neighbours differ");
    for c in [a, b] {
        assert_ne!(c, "#f08c00", "orange is kept for conditions");
        assert!(all
            .iter()
            .any(|e| e["type"] == "rectangle" && e["strokeColor"] == c));
    }
    assert_eq!(stroke_of(&all, "IF APPROVED"), "#f08c00");
    assert_eq!(stroke_of(&all, "NOTE: only when"), "#f08c00");
}

#[test]
fn a_note_can_sit_left_of_the_screenshot() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": [
            {"lines": ["User clicks Confirm"], "anchor": "action_confirm", "side": "left"},
            {"lines": ["Expiration rule"], "anchor": "validity_date", "side": "right"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["a"])).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let all = live(&scene);
    let image = all.iter().find(|e| e["type"] == "image").unwrap();
    let ix = image["x"].as_f64().unwrap();
    let left = find_text(&all, "User clicks");
    let right = find_text(&all, "Expiration rule");
    assert!(
        left["x"].as_f64().unwrap() + left["width"].as_f64().unwrap() < ix,
        "left note left of the image"
    );
    assert!(right["x"].as_f64().unwrap() > ix);
}

#[test]
fn a_flow_arrow_goes_from_a_button_on_one_screen_to_the_next_screen() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "draft", "page": "/odoo/sales/1"},
            {"name": "ready", "page": "/odoo/sales/1"}]}],
        "links": [{"from": "draft", "from_anchor": "action_confirm", "to": "ready", "label": "Mark as To Do"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["draft", "ready"])).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let all = live(&scene);
    let images: Vec<&Value> = all.iter().filter(|e| e["type"] == "image").collect();
    let arrow = all
        .iter()
        .find(|e| e["type"] == "arrow")
        .expect("a flow arrow");
    let (ax, ay) = (arrow["x"].as_f64().unwrap(), arrow["y"].as_f64().unwrap());
    // It starts at the clicked button (outlined in the same colour), inside the
    // first screenshot, and leaves it downwards.
    let first = images
        .iter()
        .min_by(|a, b| a["y"].as_f64().partial_cmp(&b["y"].as_f64()).unwrap())
        .unwrap();
    let (fx, fw) = (
        first["x"].as_f64().unwrap(),
        first["width"].as_f64().unwrap(),
    );
    assert!(
        ay > first["y"].as_f64().unwrap()
            && ay < first["y"].as_f64().unwrap() + first["height"].as_f64().unwrap() / 2.0,
        "at the button"
    );
    assert!(
        ax > fx && ax < fx + fw / 2.0,
        "level with the Confirm button, on the left"
    );
    assert!(all
        .iter()
        .any(|e| e["type"] == "rectangle" && e["strokeColor"] == arrow["strokeColor"]));
    find_text(&all, "Mark as To Do");
}

#[test]
fn note_sides_must_be_known_words() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": [
            {"lines": ["x"], "side": "middle"}]}]}]
    }));
    assert!(validate(&p).unwrap_err().to_string().contains("side"));
}

#[test]
fn no_arrow_is_drawn_round_a_screenshot_in_the_way() {
    // Three screens side by side; an arrow from the first to the third would cross
    // the second.
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "horizontal": true, "screens": [
            {"name": "ready", "page": "/odoo/sales/1"},
            {"name": "done", "page": "/odoo/sales/1"},
            {"name": "draft", "page": "/odoo/sales/1"}]}],
        "links": [{"from": "ready", "from_anchor": "action_confirm", "to": "draft", "label": "Reject"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["ready", "done", "draft"])).unwrap();
    // An arrow round the page reads badly: none, and the AI is told to reorder.
    assert!(
        report.warnings.iter().any(|w| w.contains("is not drawn")),
        "{:?}",
        report.warnings
    );
    assert!(!live(&scene).iter().any(|e| e["type"] == "arrow"));
}

#[test]
fn a_plain_link_over_another_screen_is_reported_not_drawn() {
    // A plain link from the first to the third screen of a row would cross the
    // middle screenshot: it is not drawn, and the build says so, to be fixed.
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "horizontal": true, "screens": [
            {"name": "a", "page": "/odoo/sales/1"},
            {"name": "b", "page": "/odoo/sales/1"},
            {"name": "c", "page": "/odoo/sales/1"}]}],
        "links": [{"from": "a", "to": "c", "label": "rule"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["a", "b", "c"])).unwrap();
    assert!(
        report.warnings.iter().any(|w| w.contains("is not drawn")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn a_clean_spec_has_no_layout_warning() {
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &sample(), &shots(&["today", "expected"])).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
}

#[test]
fn notes_spread_around_the_screenshot_without_overlapping() {
    // Three header buttons side by side and a list cell low on the screen: the
    // buttons' notes form a row above in the buttons' order, the cell's note goes
    // below, and no text overlaps another or the screenshot.
    let mut shot = quotation();
    shot.map
        .push(el("button", "action_a", "Ask", 140.0, 120.0, 60.0, 30.0));
    shot.map
        .push(el("button", "action_b", "Reject", 210.0, 120.0, 60.0, 30.0));
    shot.map
        .push(el("cell", "price_unit", "10.00", 700.0, 820.0, 80.0, 24.0));
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": [
            {"lines": ["New Button \"Reject\"", "Invisible: if Status is NOT To Approve"], "anchor": "action_b"},
            {"lines": ["Confirm hidden while waiting"], "anchor": "action_confirm"},
            {"lines": ["New Button \"Ask\"", "Invisible: if no discount above max"], "anchor": "action_a"},
            {"lines": ["Unit price: read-only"], "anchor": "cell:price_unit"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let all = live(&scene);
    let image = all.iter().find(|e| e["type"] == "image").unwrap();
    let iy = image["y"].as_f64().unwrap();
    let bottom = iy + image["height"].as_f64().unwrap();
    let x_of = |t: &str| find_text(&all, t)["x"].as_f64().unwrap();
    // Reject's note would slide too far right of its button: it goes to the right
    // side, above the buttons, where its arrow passes over no other button.
    let reject = find_text(&all, "New Button \"Reject\"");
    let ix = image["x"].as_f64().unwrap();
    let iw = image["width"].as_f64().unwrap();
    assert!(reject["x"].as_f64().unwrap() > ix + iw);
    assert!(reject["y"].as_f64().unwrap() + reject["height"].as_f64().unwrap() < iy + 120.0);
    for t in ["Confirm hidden", "New Button \"Ask\""] {
        let n = find_text(&all, t);
        assert!(
            n["y"].as_f64().unwrap() + n["height"].as_f64().unwrap() < iy,
            "{t} above"
        );
    }
    assert!(x_of("Confirm hidden") < x_of("New Button \"Ask\""));
    assert!(find_text(&all, "Unit price")["y"].as_f64().unwrap() > bottom);
}

#[test]
fn a_screen_can_show_an_example_record_of_a_new_model() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "prototype": {"models": [{"model": "x_request", "label": "Request", "samples": [{"x_name": "MR/0001"}]}]},
        "sections": [{"title": "R", "screens": [
            {"name": "list", "page": "model:x_request"},
            {"name": "form", "page": "model:x_request/1"},
            {"name": "new", "page": "model:x_request/new"}]}]
    }));
    assert!(validate(&p).is_ok(), "{:?}", validate(&p));
    let bad = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "model:x_other/1"}]}]
    }));
    assert!(validate(&bad).is_err());
}

#[test]
fn a_popup_odoo_could_not_open_is_drawn_beside_the_screen() {
    let mut shot = quotation();
    shot.problems.push(ShotProblem::PopupFailed {
        page: "/odoo/sales/1".into(),
        why: "no dialog".into(),
    });
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1",
            "scenario": {"popup": {"title": "Validation Error", "message": "Discount above the team maximum", "buttons": ["Ok"]}}}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = texts(&scene);
    assert!(
        all.iter().any(|t| t.starts_with("Validation Error")
            && t.contains("Discount above")
            && t.contains("[ Ok ]")),
        "{all:?}"
    );
}

#[test]
fn a_crowded_note_goes_in_empty_space_inside_the_screenshot() {
    // Six fields one under the other on the right half: their notes cannot all be
    // level with them in the right column, so later ones use the empty space next
    // to their field, covering nothing on the screen.
    let mut shot = quotation();
    let mut notes = Vec::new();
    for i in 0..6 {
        let name = format!("f{i}");
        shot.map.push(el(
            "field",
            &name,
            "x",
            800.0,
            300.0 + 20.0 * i as f64,
            150.0,
            16.0,
        ));
        notes.push(json!({"lines": [format!("Note {i}"), "second line", "third line"], "anchor": format!("field:{name}")}));
    }
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": notes}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = live(&scene);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let image = all.iter().find(|e| e["type"] == "image").unwrap();
    let right_edge = image["x"].as_f64().unwrap() + image["width"].as_f64().unwrap();
    let inside = (0..6)
        .filter(|i| find_text(&all, &format!("Note {i}"))["x"].as_f64().unwrap() < right_edge)
        .count();
    assert!(inside > 0, "some notes use the empty space inside");
}

#[test]
fn a_new_field_note_lists_its_rules_in_plain_words() {
    let mut shot = quotation();
    shot.map.push(el(
        "field",
        "request_date",
        "Dec 1",
        300.0,
        380.0,
        200.0,
        24.0,
    ));
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "prototype": {"models": [{"model": "x_material_request", "label": "Material Request", "technical": "material.request"}]},
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "model:x_material_request/1", "model": "x_material_request",
            "new_fields": [{"near": "x_name", "label": "Request Date", "technical": "request_date", "type": "date",
                "default": "today", "invisible": "when in Draft", "readonly": "once Approved"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = texts(&scene);
    assert!(
        all.iter().any(|t| t
            == "[NEW] Request Date (request_date), date\ndefault today\ninvisible when in Draft\nreadonly once Approved"),
        "{all:?}"
    );
    assert!(
        all.iter()
            .any(|t| t == "[NEW] Material Request (material.request)"),
        "{all:?}"
    );
}

#[test]
fn a_column_a_note_points_at_is_shown_even_when_hidden_by_default() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "model": "sale.order",
            "notes": [{"lines": ["Disc.% (discount)"], "anchor": "column:discount"},
                      {"lines": ["Total"], "anchor": "row:amount_total"}]}]}]
    }));
    specs_mcp::plan::auto_prototype(&mut p);
    let shows = &p.prototype.as_ref().unwrap().shows;
    assert_eq!(shows.len(), 1);
    assert_eq!(
        (shows[0].model.as_str(), shows[0].field.as_str()),
        ("sale.order", "discount")
    );
}

#[test]
fn a_link_between_stacked_screens_runs_down_the_margin() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "draft", "page": "/odoo/sales/1"},
            {"name": "ready", "page": "/odoo/sales/1"}]}],
        "links": [{"from": "draft", "from_anchor": "action_confirm", "to": "ready", "to_anchor": "validity_date", "label": "Confirm"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &p, &shots(&["draft", "ready"])).unwrap();
    let all = live(&scene);
    let ix = all.iter().find(|e| e["type"] == "image").unwrap()["x"]
        .as_f64()
        .unwrap();
    let arrow = all.iter().find(|e| e["type"] == "arrow").unwrap();
    let x0 = arrow["x"].as_f64().unwrap();
    let xs: Vec<f64> = arrow["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| x0 + q[0].as_f64().unwrap())
        .collect();
    // Confirm is on the left of the screen: the arrow goes down the left margin.
    assert!(xs.iter().any(|x| *x < ix), "{xs:?} vs image at {ix}");
    let label = find_text(&all, "Confirm");
    assert!(label["x"].as_f64().unwrap() + label["width"].as_f64().unwrap() < ix);
}

#[test]
fn rules_written_as_code_are_flagged_for_plain_words() {
    let mut shot = quotation();
    shot.map.push(el(
        "field",
        "request_date",
        "Dec 1",
        300.0,
        380.0,
        200.0,
        24.0,
    ));
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "model": "sale.order",
            "new_fields": [{"near": "validity_date", "label": "Request Date", "technical": "request_date", "type": "date",
                "readonly": "state != 'draft'", "domain": "[('purchase_ok', '=', True)]"}],
            "notes": [{"anchor": "row:validity_date", "lines": ["shown if qty_invoiced > qty_received"]}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let w = report.warnings.join("\n");
    assert!(w.contains("state != 'draft'"), "{w}");
    assert!(
        !w.contains("Request Date"),
        "the field's own name is fine: {w}"
    );
    assert!(w.contains("purchase_ok"), "{w}");
    assert!(w.contains("qty_invoiced > qty_received"), "{w}");
}

#[test]
fn a_new_field_type_is_said_in_plain_words() {
    let mut shot = quotation();
    shot.map.push(el(
        "field",
        "x_approver",
        "Mitchell",
        300.0,
        380.0,
        200.0,
        24.0,
    ));
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "model": "sale.order",
            "new_fields": [{"near": "validity_date", "label": "Approver", "technical": "x_approver", "type": "many2one (res.users)"}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = texts(&scene);
    assert!(
        all.iter()
            .any(|t| t == "[NEW] Approver (x_approver), many2one to res.users"),
        "{all:?}"
    );
}

/// The vertical runs of every arrow, as (x, y_top, y_bottom).
fn vertical_runs(all: &[serde_json::Value]) -> Vec<Vec<(f64, f64, f64)>> {
    all.iter()
        .filter(|e| e["type"] == "arrow")
        .map(|a| {
            let (x0, y0) = (a["x"].as_f64().unwrap(), a["y"].as_f64().unwrap());
            let pts: Vec<(f64, f64)> = a["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| (x0 + q[0].as_f64().unwrap(), y0 + q[1].as_f64().unwrap()))
                .collect();
            pts.windows(2)
                .filter(|w| (w[0].0 - w[1].0).abs() < 0.5 && (w[0].1 - w[1].1).abs() > 1.0)
                .map(|w| (w[0].0, w[0].1.min(w[1].1), w[0].1.max(w[1].1)))
                .collect()
        })
        .collect()
}

#[test]
fn links_down_the_same_margin_take_their_own_lanes() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "draft", "page": "/odoo/sales/1"},
            {"name": "ready", "page": "/odoo/sales/1"}]}],
        "links": [
            {"from": "draft", "from_anchor": "action_confirm", "to": "ready", "to_anchor": "validity_date", "label": "Confirm"},
            {"from": "draft", "from_anchor": "action_confirm", "to": "ready", "label": "Also"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["draft", "ready"])).unwrap();
    let runs: Vec<(f64, f64, f64)> = vertical_runs(&live(&scene)).into_iter().flatten().collect();
    for (i, a) in runs.iter().enumerate() {
        for b in &runs[i + 1..] {
            let shared = (a.0 - b.0).abs() < 8.0 && a.1 < b.2 && b.1 < a.2;
            assert!(!shared, "two arrows run on the same line: {a:?} {b:?}");
        }
    }
    assert!(
        !report.warnings.iter().any(|w| w.contains("same line")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn arrows_running_on_the_same_line_are_found() {
    use specs_mcp::plan::overlapping_arrows;
    let down = vec![(0.0, 0.0), (0.0, 100.0)];
    let beside = vec![(3.0, 50.0), (3.0, 200.0)];
    let apart = vec![(40.0, 0.0), (40.0, 100.0)];
    let across = vec![(-50.0, 50.0), (50.0, 50.0)];
    let along = vec![(10.0, 52.0), (80.0, 52.0)];
    assert_eq!(overlapping_arrows(&[down.clone(), beside]), vec![(0, 1)]);
    assert!(overlapping_arrows(&[down.clone(), apart]).is_empty());
    // Crossing is fine, running along each other is not.
    assert!(overlapping_arrows(&[down, across.clone()]).is_empty());
    assert_eq!(overlapping_arrows(&[across, along]), vec![(0, 1)]);
}

#[test]
fn links_between_screens_side_by_side_take_their_own_lanes() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "horizontal": true, "screens": [
            {"name": "draft", "page": "/odoo/sales/1"},
            {"name": "ready", "page": "/odoo/sales/1"}]}],
        "links": [
            {"from": "draft", "from_anchor": "action_confirm", "to": "ready", "to_anchor": "validity_date", "label": "Confirm"},
            {"from": "draft", "from_anchor": "action_confirm", "to": "ready", "to_anchor": "validity_date", "label": "Again"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["draft", "ready"])).unwrap();
    assert!(
        !report.warnings.iter().any(|w| w.contains("same line")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn header_notes_that_would_drift_far_from_their_button_go_to_a_side_instead() {
    let mut shot = quotation();
    let names = ["b1", "b2", "b3", "b4", "b5", "b6"];
    for (i, n) in names.iter().enumerate() {
        shot.map.push(el(
            "button",
            n,
            n,
            150.0 + i as f64 * 100.0,
            120.0,
            90.0,
            30.0,
        ));
    }
    let notes: Vec<_> = names
        .iter()
        .map(|n| json!({"anchor": format!("button:{n}"), "lines": [format!("{n}: a rather long note about this button")]}))
        .collect();
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": notes}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = live(&scene);
    let image = all.iter().find(|e| e["type"] == "image").unwrap();
    let (iy, ih) = (
        image["y"].as_f64().unwrap(),
        image["height"].as_f64().unwrap(),
    );
    // The buttons' top, on the canvas: no arrow to them goes lower, so none cuts
    // through the header or the form.
    let buttons_top = iy + 120.0 * ih / 900.0;
    for a in all.iter().filter(|e| e["type"] == "arrow") {
        let y0 = a["y"].as_f64().unwrap();
        for q in a["points"].as_array().unwrap() {
            let y = y0 + q[1].as_f64().unwrap();
            assert!(
                y <= buttons_top + 1.0,
                "an arrow goes down to {y}, buttons at {buttons_top}: {a}"
            );
        }
    }
}

#[test]
fn the_chatter_is_kept_only_where_a_note_or_link_points_into_it() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "form", "page": "/odoo/sales/1", "notes": [{"anchor": "row:validity_date", "lines": ["x"]}]},
            {"name": "todo", "page": "/odoo/sales/1", "notes": [{"anchor": "activity:Grant Approval", "lines": ["x"]}]},
            {"name": "linked", "page": "/odoo/sales/1"}]}],
        "links": [{"from": "form", "to": "linked", "to_anchor": "message:Approved"}]
    }));
    let needs = |name: &str| {
        let s = specs_mcp::plan::screens(&p)
            .into_iter()
            .find(|s| s.name == name)
            .unwrap();
        specs_mcp::plan::needs_chatter(&p, s)
    };
    assert!(!needs("form"));
    assert!(needs("todo"));
    assert!(needs("linked"));
}

#[test]
fn method_report_and_group_names_are_flagged_but_field_names_are_fine() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": [
            {"anchor": "button:action_confirm", "lines": ["Confirm Order (button_confirm)", "hidden unless Approved"]},
            {"lines": ["Purchase Order PDF (purchase.report_purchaseorder)"]},
            {"lines": ["Discounts (group_discount_per_so_line)"]},
            {"lines": ["Department (x_department_id), Total (amount_total)"]}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["a"])).unwrap();
    let w = report.warnings.join("\n");
    assert!(w.contains("button_confirm"), "{w}");
    assert!(w.contains("purchase.report_purchaseorder"), "{w}");
    assert!(w.contains("group_discount_per_so_line"), "{w}");
    assert!(!w.contains("x_department_id"), "{w}");
}

/// How far each arrow runs across the screenshot (canvas units).
fn across_image(all: &[serde_json::Value]) -> Vec<f64> {
    let img = all.iter().find(|e| e["type"] == "image").unwrap();
    let n = |e: &serde_json::Value, k: &str| e[k].as_f64().unwrap();
    let (x0, y0) = (n(img, "x"), n(img, "y"));
    let (x1, y1) = (x0 + n(img, "width"), y0 + n(img, "height"));
    all.iter()
        .filter(|e| e["type"] == "arrow")
        .map(|a| {
            let p: Vec<(f64, f64)> = a["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| {
                    (
                        n(a, "x") + q[0].as_f64().unwrap(),
                        n(a, "y") + q[1].as_f64().unwrap(),
                    )
                })
                .collect();
            p.windows(2)
                .map(|w| {
                    let len = ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt();
                    (0..100)
                        .filter(|i| {
                            let t = *i as f64 / 100.0;
                            let (x, y) = (
                                w[0].0 + (w[1].0 - w[0].0) * t,
                                w[0].1 + (w[1].1 - w[0].1) * t,
                            );
                            x > x0 && x < x1 && y > y0 && y < y1
                        })
                        .count() as f64
                        * len
                        / 100.0
                })
                .sum()
        })
        .collect()
}

#[test]
fn a_note_about_a_pop_up_points_at_its_border() {
    let mut shot = quotation();
    shot.map.push(el(
        "dialog",
        "dialog",
        "Approval needed",
        300.0,
        250.0,
        840.0,
        300.0,
    ));
    shot.map
        .push(el("dialog", "", "Ok", 700.0, 500.0, 60.0, 30.0));
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1",
            "notes": [{"anchor": "dialog:Ok", "lines": ["Shown when Confirm is clicked"]}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let across = across_image(&live(&scene));
    assert!(across.iter().all(|d| *d < 350.0), "{across:?}");
}

#[test]
fn a_link_from_deep_inside_a_screen_leaves_from_its_border() {
    let shot = || {
        let mut s = quotation();
        s.map
            .push(el("field", "x_mid", "Mid", 620.0, 500.0, 120.0, 24.0));
        s
    };
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "one", "page": "/odoo/sales/1"},
            {"name": "two", "page": "/odoo/sales/1"}]}],
        "links": [{"from": "one", "from_anchor": "field:x_mid", "to": "two", "to_anchor": "field:x_mid", "label": "copied"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let shots: HashMap<String, ShotData> =
        [("one".to_string(), shot()), ("two".to_string(), shot())]
            .into_iter()
            .collect();
    build(&mut scene, &p, &shots).unwrap();
    let all = live(&scene);
    for img in all.iter().filter(|e| e["type"] == "image") {
        let only: Vec<serde_json::Value> = all
            .iter()
            .filter(|e| e["type"] != "image" || e["id"] == img["id"])
            .cloned()
            .collect();
        let across = across_image(&only);
        assert!(across.iter().all(|d| *d < 200.0), "{across:?}");
    }
}

#[test]
fn notes_pushed_below_their_field_reach_it_without_crossing_other_notes() {
    // Four fields close together on the right: their notes stack down the right
    // column, lower than their fields.
    let mut shot = quotation();
    let names = ["x_a", "x_b", "x_c", "x_d"];
    for (i, n) in names.iter().enumerate() {
        shot.map.push(el(
            "field",
            n,
            n,
            900.0,
            400.0 + i as f64 * 30.0,
            200.0,
            24.0,
        ));
    }
    let notes: Vec<_> = names
        .iter()
        .map(|n| json!({"anchor": format!("field:{n}"), "lines": [format!("{n} first line"), "second line", "third line"]}))
        .collect();
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": notes}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(
        &mut scene,
        &p,
        &[("a".to_string(), shot)].into_iter().collect(),
    )
    .unwrap();
    let all = live(&scene);
    let texts: Vec<&serde_json::Value> = all.iter().filter(|e| e["type"] == "text").collect();
    let n = |e: &serde_json::Value, k: &str| e[k].as_f64().unwrap();
    let arrows: Vec<&serde_json::Value> = all.iter().filter(|e| e["type"] == "arrow").collect();
    for a in &arrows {
        let pts: Vec<(f64, f64)> = a["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| {
                (
                    n(a, "x") + q[0].as_f64().unwrap(),
                    n(a, "y") + q[1].as_f64().unwrap(),
                )
            })
            .collect();
        let own = a["startBinding"]["elementId"].clone();
        for t in texts.iter().filter(|t| t["id"] != own) {
            let hit = pts.windows(2).any(|w| {
                (1..50).any(|i| {
                    let f = i as f64 / 50.0;
                    let (x, y) = (
                        w[0].0 + (w[1].0 - w[0].0) * f,
                        w[0].1 + (w[1].1 - w[0].1) * f,
                    );
                    x > n(t, "x") + 2.0
                        && x < n(t, "x") + n(t, "width") - 2.0
                        && y > n(t, "y") + 2.0
                        && y < n(t, "y") + n(t, "height") - 2.0
                })
            });
            assert!(
                !hit,
                "an arrow runs through {} {} {}: {}",
                t["text"], t["x"], t["y"], a["points"]
            );
        }
    }
    let lines: Vec<Vec<(f64, f64)>> = arrows
        .iter()
        .map(|a| {
            a["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| {
                    (
                        n(a, "x") + q[0].as_f64().unwrap(),
                        n(a, "y") + q[1].as_f64().unwrap(),
                    )
                })
                .collect()
        })
        .collect();
    assert!(
        specs_mcp::plan::crossing_arrows(&lines).is_empty(),
        "arrows cross"
    );
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
}

#[test]
fn crossing_arrows_are_found() {
    use specs_mcp::plan::crossing_arrows;
    let a = vec![(0.0, 0.0), (100.0, 100.0)];
    let b = vec![(0.0, 100.0), (100.0, 0.0)];
    let c = vec![(200.0, 0.0), (300.0, 0.0)];
    assert_eq!(crossing_arrows(&[a.clone(), b]), vec![(0, 1)]);
    assert!(crossing_arrows(&[a, c]).is_empty());
}

#[test]
fn a_link_takes_the_side_where_it_crosses_no_note() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "one", "page": "/odoo/sales/1"},
            {"name": "two", "page": "/odoo/sales/1",
             "notes": [{"anchor": "field:validity_date", "lines": ["Expiration: a note level with the field"]}]}]}],
        "links": [{"from": "one", "from_anchor": "action_confirm", "to": "two", "to_anchor": "field:validity_date"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &p, &shots(&["one", "two"])).unwrap();
    let all = live(&scene);
    let n = |e: &serde_json::Value, k: &str| e[k].as_f64().unwrap();
    let note = find_text(&all, "Expiration: a note");
    for a in all
        .iter()
        .filter(|e| e["type"] == "arrow" && e["startBinding"].is_null())
    {
        let pts: Vec<(f64, f64)> = a["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| {
                (
                    n(a, "x") + q[0].as_f64().unwrap(),
                    n(a, "y") + q[1].as_f64().unwrap(),
                )
            })
            .collect();
        let hit = pts.windows(2).any(|w| {
            (1..50).any(|i| {
                let f = i as f64 / 50.0;
                let (x, y) = (
                    w[0].0 + (w[1].0 - w[0].0) * f,
                    w[0].1 + (w[1].1 - w[0].1) * f,
                );
                x > n(note, "x")
                    && x < n(note, "x") + n(note, "width")
                    && y > n(note, "y")
                    && y < n(note, "y") + n(note, "height")
            })
        });
        assert!(!hit, "the link runs through the note");
    }
}

#[test]
fn how_it_is_built_stays_out_of_the_drawing() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "text": ["Automation rule on sale.order when it is confirmed"],
            "screens": [{"name": "a", "page": "/odoo/sales/1", "notes": [
                {"lines": ["A server action posts the message"]},
                {"lines": ["Works on Odoo Online"]},
                {"lines": ["Blocked until the manager approves"]}]}]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["a"])).unwrap();
    let w = report.warnings.join("\n");
    for words in ["Automation rule", "server action", "Odoo Online"] {
        assert!(w.contains(words), "{words}: {w}");
    }
    assert!(!w.contains("Blocked until"), "{w}");
}

/// Every arrow through a text it does not start from, and every pair of crossing
/// arrows, on the canvas.
fn tangles(all: &[serde_json::Value]) -> Vec<String> {
    let n = |e: &serde_json::Value, k: &str| e[k].as_f64().unwrap();
    let arrows: Vec<(&serde_json::Value, Vec<(f64, f64)>)> = all
        .iter()
        .filter(|e| e["type"] == "arrow")
        .map(|a| {
            let pts = a["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| {
                    (
                        n(a, "x") + q[0].as_f64().unwrap(),
                        n(a, "y") + q[1].as_f64().unwrap(),
                    )
                })
                .collect();
            (a, pts)
        })
        .collect();
    let mut found = Vec::new();
    for (a, pts) in &arrows {
        for t in all
            .iter()
            .filter(|e| e["type"] == "text" && e["id"] != a["startBinding"]["elementId"])
        {
            let hit = pts.windows(2).any(|w| {
                (1..50).any(|i| {
                    let f = i as f64 / 50.0;
                    let (x, y) = (
                        w[0].0 + (w[1].0 - w[0].0) * f,
                        w[0].1 + (w[1].1 - w[0].1) * f,
                    );
                    x > n(t, "x") + 3.0
                        && x < n(t, "x") + n(t, "width") - 3.0
                        && y > n(t, "y") + 3.0
                        && y < n(t, "y") + n(t, "height") - 3.0
                })
            });
            if hit {
                found.push(format!("through {}", t["text"]));
            }
        }
    }
    let lines: Vec<Vec<(f64, f64)>> = arrows.into_iter().map(|(_, p)| p).collect();
    for (i, j) in specs_mcp::plan::crossing_arrows(&lines) {
        found.push(format!("arrows {i} and {j} cross"));
    }
    found
}

#[test]
fn stacked_screens_line_up_and_links_keep_clear_of_notes() {
    // The second screen has notes on both sides, level with the field the links
    // end on; the first has none on its left. Two links, one inside the other.
    let shot = || {
        let mut s = quotation();
        s.map
            .push(el("field", "x_right", "R", 1000.0, 300.0, 200.0, 24.0));
        s
    };
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "one", "page": "/odoo/sales/1"},
            {"name": "two", "page": "/odoo/sales/1", "notes": [
                {"anchor": "field:validity_date", "lines": ["Expiration: a long note on the left side"]},
                {"anchor": "field:x_right", "lines": ["A note on the right side"]}]},
            {"name": "three", "page": "/odoo/sales/1"}]}],
        "links": [
            {"from": "two", "from_anchor": "action_confirm", "to": "three", "to_anchor": "field:validity_date"},
            {"from": "one", "from_anchor": "action_confirm", "to": "two", "to_anchor": "field:validity_date"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let shots: HashMap<String, ShotData> = ["one", "two", "three"]
        .iter()
        .map(|n| (n.to_string(), shot()))
        .collect();
    let report = build(&mut scene, &p, &shots).unwrap();
    let all = live(&scene);
    let xs: Vec<f64> = all
        .iter()
        .filter(|e| e["type"] == "image")
        .map(|e| e["x"].as_f64().unwrap())
        .collect();
    assert!(
        xs.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5),
        "lined up: {xs:?}"
    );
    assert_eq!(tangles(&all), Vec::<String>::new());
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
}

#[test]
fn screens_of_different_sections_line_up_too() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [
            {"title": "A", "screens": [{"name": "one", "page": "/odoo/sales/1"}]},
            {"title": "B", "screens": [{"name": "two", "page": "/odoo/sales/1", "notes": [
                {"anchor": "field:validity_date", "lines": ["Expiration: a long note on the left side"]}]}]}],
        "links": [{"from": "one", "from_anchor": "action_confirm", "to": "two", "to_anchor": "field:validity_date"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    build(&mut scene, &p, &shots(&["one", "two"])).unwrap();
    let all = live(&scene);
    let xs: Vec<f64> = all
        .iter()
        .filter(|e| e["type"] == "image")
        .map(|e| e["x"].as_f64().unwrap())
        .collect();
    assert!(
        xs.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5),
        "lined up: {xs:?}"
    );
    assert_eq!(tangles(&all), Vec::<String>::new());
}

#[test]
fn a_link_between_screens_side_by_side_keeps_clear_of_notes_in_the_gap() {
    let shot = || {
        let mut s = quotation();
        s.map
            .push(el("field", "x_right", "R", 1200.0, 300.0, 200.0, 24.0));
        s
    };
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "horizontal": true, "screens": [
            {"name": "one", "page": "/odoo/sales/1", "notes": [
                {"anchor": "field:x_right", "lines": ["A note in the gap"]}]},
            {"name": "two", "page": "/odoo/sales/1"}]}],
        "links": [{"from": "one", "from_anchor": "field:x_right", "to": "two", "to_anchor": "field:validity_date"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let shots: HashMap<String, ShotData> =
        [("one".to_string(), shot()), ("two".to_string(), shot())]
            .into_iter()
            .collect();
    build(&mut scene, &p, &shots).unwrap();
    assert_eq!(tangles(&live(&scene)), Vec::<String>::new());
}

#[test]
fn comparisons_with_numbers_are_put_in_words_and_impossible_sides_dropped() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "text": ["Orders with Total > 5,000 need approval"],
            "screens": [{"name": "a", "page": "/odoo/sales/1", "model": "sale.order",
                "notes": [{"anchor": "field:validity_date", "side": "top",
                    "lines": ["blocked if a discount >= 15%", "reminder when < 3 days left", "only if Total <= 100"]}]}]}],
        "tests": ["Order of 6,000 (Total > 5,000) -> needs approval"]
    }));
    specs_mcp::plan::heal(&mut p);
    let s = &p.sections[0];
    assert_eq!(s.text[0], "Orders with Total above 5,000 need approval");
    let n = &s.screens[0].notes[0];
    assert_eq!(n.side, None);
    assert_eq!(
        n.lines,
        [
            "blocked if a discount at least 15%",
            "reminder when below 3 days left",
            "only if Total at most 100"
        ]
    );
    assert_eq!(
        p.tests[0],
        "Order of 6,000 (Total above 5,000) -> needs approval"
    );
    assert!(validate(&p).is_ok());
}

#[test]
fn a_menu_path_is_plain_words_but_a_comparison_of_names_is_not() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "text": ["Managers come from Employees > Departments",
            "shown if qty_invoiced > qty_received"]}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let w = build(&mut scene, &p, &shots(&[]))
        .unwrap()
        .warnings
        .join("\n");
    assert!(!w.contains("Employees > Departments"), "{w}");
    assert!(w.contains("qty_invoiced > qty_received"), "{w}");
}

#[test]
fn a_link_to_something_not_on_its_screen_goes_to_the_screen_and_is_reported() {
    let p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [
            {"name": "a", "page": "/odoo/sales/1", "model": "sale.order"},
            {"name": "b", "page": "/odoo/sales/1", "model": "sale.order"}]}],
        "links": [{"from": "a", "to": "b", "from_anchor": "button:action_confirm", "to_anchor": "activity:Approve it"}]
    }));
    let mut scene = Scene::parse(EMPTY).unwrap();
    let report = build(&mut scene, &p, &shots(&["a", "b"])).expect("built, not refused");
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("activity:Approve it")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn healing_keeps_everything_else_of_the_plan() {
    let mut p = sample();
    let before = serde_json::to_value(&p).unwrap();
    specs_mcp::plan::heal(&mut p);
    assert_eq!(serde_json::to_value(&p).unwrap(), before);
    assert_eq!(
        p.sections[1].screens[0].new_fields[0].technical,
        "x_delivery_deadline"
    );
    assert_eq!(p.sections[1].screens[0].new_fields[0].near, "validity_date");
}

#[test]
fn a_new_field_in_a_new_tab_is_prototyped_in_that_tab() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "model": "sale.order",
            "new_fields": [{"tab": "Approval", "label": "Approved By", "technical": "x_approved_by",
                "type": "many2one (res.users)"}]}]}]
    }));
    specs_mcp::plan::auto_prototype(&mut p);
    let f = &p.prototype.as_ref().unwrap().fields[0];
    assert_eq!(f.tab.as_deref(), Some("Approval"));
    assert_eq!(f.after, None);
    assert!(validate(&p).is_ok());
}

#[test]
fn a_pop_ups_field_already_prototyped_on_its_own_model_is_not_copied_onto_the_screen() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "prototype": {"models": [{"model": "x_reject_wizard", "label": "Reject"}],
            "fields": [{"model": "x_reject_wizard", "name": "x_reason", "label": "Reason", "type": "text"}]},
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/purchase/5", "model": "purchase.order",
            "scenario": {"open_form": "x_reject_wizard"},
            "new_fields": [{"near": "x_reason", "label": "Reason", "technical": "x_reason", "type": "text"}]}]}]
    }));
    specs_mcp::plan::auto_prototype(&mut p);
    let fields = &p.prototype.as_ref().unwrap().fields;
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert_eq!(fields[0].model, "x_reject_wizard");
}

#[test]
fn a_new_models_name_field_is_not_made_twice() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "prototype": {"models": [{"model": "x_reject_wizard", "label": "Reject"}],
            "fields": [{"model": "x_reject_wizard", "name": "x_name", "label": "Name", "type": "char"},
                       {"model": "x_reject_wizard", "name": "x_reason", "label": "Reason", "type": "text"}]},
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/purchase/5"}]}]
    }));
    specs_mcp::plan::heal(&mut p);
    let names: Vec<_> = p
        .prototype
        .as_ref()
        .unwrap()
        .fields
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(names, ["x_reason"]);
}

#[test]
fn a_line_field_declared_on_its_model_is_not_copied_onto_the_orders_form() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "prototype": {"fields": [{"model": "sale.order.line", "name": "x_disc_1", "label": "Disc 1", "type": "float", "list_after": "price_unit"}]},
        "sections": [{"title": "R", "screens": [
            {"name": "a", "page": "/odoo/sales/2", "model": "sale.order",
             "new_fields": [{"near": "price_unit", "label": "Disc 1", "technical": "x_disc_1", "type": "float"}]},
            {"name": "b", "page": "/odoo/inventory/2", "model": "stock.picking",
             "new_fields": [{"near": "quantity", "label": "On Hand", "technical": "x_on_hand", "type": "float on stock.move"}]}]}]
    }));
    specs_mcp::plan::auto_prototype(&mut p);
    let fields = &p.prototype.as_ref().unwrap().fields;
    let got: Vec<_> = fields
        .iter()
        .map(|f| (f.model.as_str(), f.name.as_str(), f.relation.clone()))
        .collect();
    assert_eq!(
        got,
        [
            ("sale.order.line", "x_disc_1", None),
            ("stock.move", "x_on_hand", None)
        ]
    );
    // A line field goes in the lines' list.
    assert_eq!(fields[1].list_after.as_deref(), Some("quantity"));
    assert_eq!(fields[1].after, None);
}

#[test]
fn a_new_model_with_amounts_gets_its_currency() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "prototype": {"models": [{"model": "x_advance", "label": "Advance"}],
            "fields": [{"model": "x_advance", "name": "x_amount", "label": "Amount", "type": "monetary"}]},
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "model:x_advance"}]}]
    }));
    specs_mcp::plan::heal(&mut p);
    let fields = &p.prototype.as_ref().unwrap().fields;
    assert!(
        fields.iter().any(|f| f.model == "x_advance"
            && f.name == "x_currency_id"
            && f.field_type == "many2one"
            && f.relation.as_deref() == Some("res.currency")),
        "{fields:?}"
    );
}

#[test]
fn a_new_fields_unknown_place_is_dropped_not_refused() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/2", "model": "sale.order",
            "new_fields": [{"near": "partner_id", "label": "X", "technical": "x_x", "type": "char", "place": "left"}]}]}]
    }));
    specs_mcp::plan::heal(&mut p);
    assert!(validate(&p).is_ok());
}

#[test]
fn healing_rewords_prose_but_never_anchors_pages_or_scenario_values() {
    let mut p = plan(json!({
        "title": "T", "need": "N", "version": "19.0",
        "sections": [{"title": "R", "screens": [{"name": "a", "page": "/odoo/sales/1", "model": "sale.order",
            "scenario": {"steps": [{"do": "write", "values": {"note": "Total > 5,000"}}],
                "popup": {"title": "Limit", "message": "Amount > 5,000 needs approval"}},
            "notes": [{"anchor": "text:Total > 5,000", "lines": ["blocked when Total > 5,000"]}]}]}]
    }));
    specs_mcp::plan::heal(&mut p);
    let screen = &p.sections[0].screens[0];
    assert_eq!(screen.notes[0].lines[0], "blocked when Total above 5,000");
    assert_eq!(
        screen.notes[0].anchor.as_deref(),
        Some("text:Total > 5,000")
    );
    let scenario = serde_json::to_value(screen.scenario.as_ref().unwrap()).unwrap();
    assert_eq!(scenario["steps"][0]["values"]["note"], "Total > 5,000");
    assert_eq!(
        scenario["popup"]["message"],
        "Amount > 5,000 needs approval"
    );
}
