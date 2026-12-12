//! Real headless Chrome against a tiny fake Odoo served by the test.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use specs_mcp::browser::{screenshot, screenshots, Shot, Viewport};

const LOGIN: &str = r#"<html><body><form action="/after" method="get">
<input name="login"><input name="password" type="password"><button type="submit">Log in</button>
</form></body></html>"#;

/// Like Odoo, the view appears a moment after the page loads.
const AFTER: &str = r#"<html><body style="background:#714b67"><div class="o_action_manager"></div>
<script>setTimeout(() => {
  document.querySelector('.o_action_manager').innerHTML = '<div class="o_view_controller">Sales</div>';
}, 300);</script></body></html>"#;

/// An Odoo-like form and list at known positions (absolute, so they are exact).
const FORM: &str = r#"<html><body style="margin:0"><div class="o_action_manager"><div class="o_view_controller">
<label class="o_form_label" for="validity_date_0" style="position:absolute;left:470px;top:240px;width:80px;height:20px">Expiration</label>
<div class="o_field_widget" name="validity_date" style="position:absolute;left:590px;top:236px;width:295px;height:24px">Dec 17</div>
<button name="action_confirm" style="position:absolute;left:147px;top:116px;width:82px;height:36px">Confirm</button>
<table style="position:absolute;left:20px;top:400px"><tr><th data-name="product_id" style="width:300px;height:30px">Product</th></tr></table>
<div class="o_field_widget" name="hidden_one" style="display:none">x</div>
</div></div></body></html>"#;

/// A form with a notebook: like Odoo, only the open tab's fields are on the page.
const TABS: &str = r##"<html><body style="margin:0"><div class="o_action_manager"><div class="o_view_controller">
<div class="o_field_widget" name="partner_id" style="position:absolute;left:50px;top:60px;width:200px;height:24px">Azure</div>
<div class="o_notebook" style="position:absolute;left:20px;top:120px">
<ul class="nav"><li><a class="nav-link active" href="#" onclick="show(0);return false">Order Lines</a></li>
<li><a class="nav-link" href="#" onclick="show(1);return false">Approval</a></li></ul>
<div id="page" style="width:600px;height:200px"></div></div>
</div></div><script>
const pages = ['<div class="o_field_widget" name="order_line" style="width:500px;height:40px">Lines</div>',
  '<div class="o_field_widget" name="x_approved_by" style="width:200px;height:24px">Mitchell</div>'];
function show(i) { document.getElementById('page').innerHTML = pages[i]; }
show(0);
</script></body></html>"##;

/// A form with its chatter beside it.
const CHATTER: &str = r#"<html><head></head><body style="margin:0"><div class="o_action_manager"><div class="o_view_controller">
<div class="o_field_widget" name="partner_id" style="position:absolute;left:50px;top:100px;width:200px;height:24px">Azure</div>
<div class="o-mail-Form-chatter" style="position:absolute;left:600px;top:0;width:300px;height:400px">
<div class="o-mail-Activity">Grant Approval</div></div>
</div></div></body></html>"#;

/// A report as /report/html serves it: no Odoo web client around it, and no fields,
/// so its visible texts are what can be pointed at.
const REPORT: &str = r#"<html><body style="margin:0"><main><div class="article"><div class="page">
<h2 style="position:absolute;left:60px;top:500px;margin:0;font-size:20px">Quotation # S00003</h2>
<span style="position:absolute;left:470px;top:440px">Ready Mat</span>
</div></div></main></body></html>"#;

/// A page that opens a dialog, which blocks Chrome until someone answers it.
const ALERT: &str = r#"<html><body><div class="o_action_manager"><div class="o_view_controller">Alert</div></div>
<script>setTimeout(() => alert('Something went wrong'), 100);</script></body></html>"#;

/// Serves the fake Odoo; records the request lines it received.
fn fake_odoo() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            reader.read_line(&mut request).unwrap_or_default();
            log.lock().unwrap().push(request.trim().to_string());
            // A page that never finishes loading: keep the connection open, say nothing.
            if request.contains(" /hang") {
                std::thread::spawn(move || {
                    let _keep = stream;
                    std::thread::sleep(Duration::from_secs(600));
                });
                continue;
            }
            let body = if request.contains(" /after") || request.contains(" /odoo/sales") {
                AFTER
            } else if request.contains(" /tabs") {
                TABS
            } else if request.contains(" /chatter") {
                CHATTER
            } else if request.contains(" /form") {
                FORM
            } else if request.contains(" /alert") {
                ALERT
            } else if request.contains(" /report") {
                REPORT
            } else if request.contains(" /web/login") {
                LOGIN
            } else {
                ""
            };
            let status = if body.is_empty() {
                "404 Not Found"
            } else {
                "200 OK"
            };
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (url, seen)
}

fn png_size(bytes: &[u8]) -> (u32, u32) {
    let read = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    (read(16), read(20))
}

#[tokio::test]
async fn logs_in_waits_for_the_view_and_saves_a_png() {
    let (url, seen) = fake_odoo();
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("sales.png");

    tokio::time::timeout(
        Duration::from_secs(60),
        screenshot(
            &url,
            "/odoo/sales",
            Viewport {
                width: 1000,
                height: 700,
            },
            &file,
        ),
    )
    .await
    .expect("screenshot timed out")
    .unwrap();

    let png = std::fs::read(&file).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    // Full width, cropped under the page's content.
    let (w, h) = png_size(&png);
    assert!(w == 1000 && h > 200 && h <= 700, "{w}x{h}");
    let requests = seen.lock().unwrap().clone();
    assert!(
        requests
            .iter()
            .any(|r| r.starts_with("GET /web/login?redirect=%2Fodoo%2Fsales")),
        "{requests:?}"
    );
    assert!(
        requests
            .iter()
            .any(|r| r.contains("login=admin") && r.contains("password=admin")),
        "{requests:?}"
    );
}

#[tokio::test]
async fn only_paths_on_the_local_odoo_are_allowed() {
    let out = tempfile::tempdir().unwrap();
    for page in [
        "https://example.com",
        "//example.com/x",
        "javascript:alert(1)",
        "odoo/sales",
    ] {
        let err = screenshot(
            "http://127.0.0.1:1",
            page,
            Viewport::default(),
            &out.path().join("x.png"),
        )
        .await;
        assert!(err.is_err(), "accepted {page}");
    }
}

#[tokio::test]
async fn a_batch_uses_one_chrome_logs_in_once_and_maps_what_is_on_screen() {
    let (url, seen) = fake_odoo();
    let out = tempfile::tempdir().unwrap();
    let shot = |page: &str, name: &str| Shot {
        page: page.into(),
        viewport: Viewport {
            width: 1000,
            height: 700,
        },
        out: out.path().join(name),
        scenario: None,
        hide_chatter: false,
        want: vec![],
    };
    let started = std::time::Instant::now();
    let maps = tokio::time::timeout(
        Duration::from_secs(90),
        screenshots(
            &url,
            &[
                shot("/form", "form.png"),
                shot("/report/html/x", "report.png"),
            ],
        ),
    )
    .await
    .expect("timed out")
    .unwrap();
    // A report page is taken as soon as it is loaded, not after the 45 s wait for
    // an Odoo view that never comes. The margin is for slow CI machines, where
    // starting Chrome alone can take 20 s.
    assert!(
        started.elapsed() < Duration::from_secs(40),
        "took {:?}",
        started.elapsed()
    );

    for name in ["form.png", "report.png"] {
        let (w, h) = png_size(&std::fs::read(out.path().join(name)).unwrap());
        assert!(w == 1000 && h > 200 && h <= 700, "{name}: {w}x{h}");
    }
    let requests = seen.lock().unwrap().clone();
    let logins = requests
        .iter()
        .filter(|r| r.contains("login=admin"))
        .count();
    assert_eq!(logins, 1, "logged in once for the batch: {requests:?}");

    let form = &maps[0].map;
    let find = |kind: &str, name: &str| {
        form.iter()
            .find(|e| e.kind.name() == kind && e.name == name)
            .unwrap_or_else(|| panic!("no {kind} {name} in {form:?}"))
    };
    let field = find("field", "validity_date");
    assert_eq!(
        (field.x, field.y, field.w, field.h),
        (590.0, 236.0, 295.0, 24.0)
    );
    assert_eq!(field.text, "Dec 17");
    let label = find("label", "validity_date");
    assert_eq!((label.x, label.y), (470.0, 240.0));
    assert_eq!(label.text, "Expiration");
    assert_eq!(find("button", "action_confirm").text, "Confirm");
    assert_eq!(find("column", "product_id").text, "Product");
    assert!(
        form.iter().all(|e| e.name != "hidden_one"),
        "hidden elements are left out"
    );

    // A report has no fields: its visible texts are mapped instead.
    let report = &maps[1].map;
    let heading = report
        .iter()
        .find(|e| e.text == "Quotation # S00003")
        .unwrap_or_else(|| panic!("{report:?}"));
    assert_eq!(
        (heading.kind.name(), heading.x, heading.y),
        ("text", 60.0, 500.0)
    );
}

#[tokio::test]
async fn a_page_that_never_loads_fails_instead_of_hanging() {
    let (url, _) = fake_odoo();
    let out = tempfile::tempdir().unwrap();
    let shot = |page: &str, name: &str| Shot {
        page: page.into(),
        viewport: Viewport::default(),
        out: out.path().join(name),
        scenario: None,
        hide_chatter: false,
        want: vec![],
    };
    let started = std::time::Instant::now();
    let result = tokio::time::timeout(
        Duration::from_secs(120),
        screenshots(&url, &[shot("/form", "a.png"), shot("/hang", "b.png")]),
    )
    .await
    .expect("hung: no page time limit");
    let err = result.unwrap_err().to_string();
    assert!(err.contains("/hang"), "{err}");
    assert!(started.elapsed() < Duration::from_secs(60));
}

#[tokio::test]
async fn a_dialog_on_the_page_does_not_block_the_screenshots() {
    let (url, _) = fake_odoo();
    let out = tempfile::tempdir().unwrap();
    let shot = |page: &str, name: &str| Shot {
        page: page.into(),
        viewport: Viewport::default(),
        out: out.path().join(name),
        scenario: None,
        hide_chatter: false,
        want: vec![],
    };
    tokio::time::timeout(
        Duration::from_secs(60),
        screenshots(&url, &[shot("/alert", "a.png"), shot("/form", "b.png")]),
    )
    .await
    .expect("hung on the dialog")
    .unwrap();
    assert!(out.path().join("b.png").is_file());
}

#[tokio::test]
async fn the_chatter_is_hidden_when_asked() {
    let (url, _) = fake_odoo();
    let out = tempfile::tempdir().unwrap();
    let shot = |name: &str, hide: bool| Shot {
        page: "/chatter".into(),
        viewport: Viewport {
            width: 1000,
            height: 700,
        },
        out: out.path().join(name),
        scenario: None,
        hide_chatter: hide,
        want: vec![],
    };
    let maps = tokio::time::timeout(
        Duration::from_secs(90),
        screenshots(&url, &[shot("with.png", false), shot("without.png", true)]),
    )
    .await
    .expect("timed out")
    .unwrap();
    let has = |i: usize, kind: &str| maps[i].map.iter().any(|e| e.kind.name() == kind);
    assert!(has(0, "activity") && has(0, "field"));
    assert!(!has(1, "activity") && has(1, "field"), "{:?}", maps[1]);
}

#[tokio::test]
async fn the_tab_holding_a_wanted_field_is_opened_and_a_missing_click_is_only_reported() {
    let (url, _) = fake_odoo();
    let out = tempfile::tempdir().unwrap();
    let shot = Shot {
        page: "/tabs".into(),
        viewport: Viewport {
            width: 1000,
            height: 700,
        },
        out: out.path().join("tabs.png"),
        scenario: Some(specs_mcp::browser::ShotScenario {
            click: Some("Other Info".into()),
            ..Default::default()
        }),
        hide_chatter: false,
        // One wanted field is on the form already, the other in a closed tab.
        want: vec!["partner_id".into(), "x_approved_by".into()],
    };
    let maps = tokio::time::timeout(Duration::from_secs(90), screenshots(&url, &[shot]))
        .await
        .expect("timed out")
        .expect("taken, not refused");
    let named = |name: &str| maps[0].map.iter().any(|e| e.name == name);
    assert!(named("x_approved_by"), "{:?}", maps[0]);
    assert!(
        maps[0]
            .problems
            .iter()
            .any(|p| p.to_string().contains("Other Info")),
        "{:?}",
        maps[0].problems
    );
}
