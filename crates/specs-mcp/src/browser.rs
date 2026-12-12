//! Screenshots of a local Odoo with headless Chrome, logged in as admin.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, ensure, Context, Result};
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::page::{
    CaptureScreenshotFormat, EventJavascriptDialogOpening, HandleJavaScriptDialogParams,
};
use chromiumoxide::handler::viewport::Viewport as ChromeViewport;
use chromiumoxide::page::ScreenshotParams;
use chromiumoxide::Page;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

/// Longest wait for Odoo to finish drawing a view; after that the page is taken as is.
const RENDER_TIMEOUT: Duration = Duration::from_secs(45);
/// Longest time for one page from opening it to its PNG; more means it is stuck.
const PAGE_TIMEOUT: Duration = Duration::from_secs(90);
/// Removing a scenario's copy after a page that hung must not hang too.
const UNDO_TIMEOUT: Duration = Duration::from_secs(30);
/// Extra time for animations and late images once Odoo looks ready.
const SETTLE: Duration = Duration::from_millis(600);
/// Submits Odoo's login form as admin when the page shows one; returns whether it did.
const LOGIN_JS: &str = "(() => { \
    const login = document.querySelector('input[name=login]'); \
    if (!login || !login.form) return false; \
    login.value = 'admin'; \
    login.form.querySelector('input[name=password]').value = 'admin'; \
    login.form.submit(); \
    return true; })()";
/// `rpc(model, method, args, kwargs)`: a model method called through Odoo's JSON-RPC
/// as the logged-in user, throwing Odoo's message on error. Inlined at the top of the
/// page scripts that need it.
pub(crate) const RPC_JS: &str = r#"
  const rpc = async (model, method, args, kwargs) => {
    const r = await fetch('/web/dataset/call_kw/' + model + '/' + method, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', method: 'call',
        params: { model, method, args, kwargs: kwargs || {} } }) });
    const j = await r.json();
    if (j.error) throw new Error((j.error.data && j.error.data.message) || j.error.message);
    return j.result;
  };
"#;
/// Visible fields, labels, buttons, list columns and tabs with their boxes; on pages
/// without any (reports), short visible texts instead. Returned as a JSON string.
const ELEMENTS_JS: &str = r#"(() => {
  const K = __KINDS__;
  const out = [], seen = new Set();
  const add = (kind, name, text, el) => {
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2 || r.bottom <= 0 || r.right <= 0 ||
        r.top >= innerHeight || r.left >= innerWidth) return;
    const st = getComputedStyle(el);
    if (st.visibility === 'hidden' || st.display === 'none' || st.opacity === '0') return;
    const t = (text || '').replace(/\s+/g, ' ').trim().slice(0, 60);
    const key = [kind, name, t, Math.round(r.x), Math.round(r.y)].join('|');
    if (seen.has(key)) return;
    seen.add(key);
    out.push({ kind, name: name || '', text: t, x: Math.round(r.x), y: Math.round(r.y),
               w: Math.round(r.width), h: Math.round(r.height) });
  };
  const all = (sel, f) => document.querySelectorAll(sel).forEach(f);
  // An open pop-up comes first: what is behind it is not what the reader sees.
  const dialog = document.querySelector('.modal.show .modal-content, .o_dialog .modal-content');
  if (dialog) {
    add(K.dialog, 'dialog', (dialog.querySelector('.modal-title') || {}).innerText, dialog);
    dialog.querySelectorAll('button, a.btn').forEach(el =>
      add(K.dialog, el.getAttribute('name') || '', el.innerText, el));
  }
  // The status bar, and each of its steps: "statusbar", "status:ready".
  all('.o_statusbar_status', el => add(K.statusbar, 'statusbar', el.innerText, el));
  all('.o_statusbar_status button, .o_statusbar_status .o_arrow_button', el =>
    add(K.status, el.getAttribute('data-value') || (el.innerText || '').trim().toLowerCase(), el.innerText, el));
  // The chatter: scheduled activities and messages.
  all('.o-mail-Activity', el => add(K.activity, '', el.innerText, el));
  all('.o-mail-Message', el => add(K.message, '', (el.querySelector('.o-mail-Message-body') || el).innerText, el));
  // List cells of the first rows, by their field: "cell:product_id".
  document.querySelectorAll('.o_data_row').forEach((row, i) => {
    if (i < 3) row.querySelectorAll('td[name]').forEach(el => add(K.cell, el.getAttribute('name'), el.innerText, el));
  });
  all('.o_field_widget[name]', el => add(K.field, el.getAttribute('name'), el.innerText, el));
  all('.o_form_label, label[for]', el =>
    add(K.label, (el.getAttribute('for') || '').replace(/_\d+$/, ''), el.innerText, el));
  all('th[data-name]', el => add(K.column, el.dataset.name, el.innerText, el));
  all('button, a.btn, .oe_stat_button', el => {
    if (el.closest('.o_statusbar_status, .modal-content, .o-mail-Chatter')) return;
    add(K.button, el.getAttribute('name'), el.innerText, el);
  });
  all('.o_notebook_headers .nav-link, .nav-tabs .nav-link', el =>
    add(K.tab, el.getAttribute('name'), el.innerText, el));
  if (!out.some(e => e.kind === K.field || e.kind === K.column)) {
    all('h1, h2, h3, h4, strong, span, td, th, p, div', el => {
      if (el.children.length) return;
      const t = (el.innerText || '').trim();
      if (t && t.length <= 60) add(K.text, '', t, el);
    });
  }
  return JSON.stringify(out.slice(0, 300));
})()"#;

/// True once an Odoo view is drawn and nothing is loading any more. A report page
/// (/report/html/...) has no web client around it: it is ready once loaded.
const READY_JS: &str = "(location.pathname.startsWith('/report/') \
    ? document.readyState === 'complete' \
    : !!document.querySelector('.o_action_manager > *, .o_home_menu')) \
    && !document.querySelector('.o_loading_indicator, .o_blockUI, .o_loading')";

/// Hides a form's chatter: the sheet then takes the whole width.
const HIDE_CHATTER_JS: &str = "(() => { const s = document.createElement('style'); \
    s.textContent = '.o-mail-Form-chatter, .o-mail-ChatterContainer { display: none !important; }'; \
    document.head.appendChild(s); return 'ok'; })()";

/// Size of the browser window, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            width: 1440,
            height: 900,
        }
    }
}

/// One page to capture: where to go, how large, and where to save the PNG.
#[derive(Debug, Clone)]
pub struct Shot {
    /// A path on the local Odoo, like `/odoo/sales`.
    pub page: String,
    pub viewport: Viewport,
    pub out: PathBuf,
    /// Put a copy of the record in a state first, and/or click a button once open.
    pub scenario: Option<ShotScenario>,
    /// Hide the chatter, so the form takes the whole width.
    pub hide_chatter: bool,
    /// Fields the spec points at: when one is in a closed tab, that tab is opened.
    pub want: Vec<String>,
}

/// What to do around one screenshot (see [`crate::scenario`]).
#[derive(Debug, Clone, Default)]
pub struct ShotScenario {
    /// The record's model, for removing the copy afterwards.
    pub model: String,
    /// Script making the copy; answers {"page", "copy"} or {"error"}.
    pub setup: Option<String>,
    /// Button text to click once the page is open.
    pub click: Option<String>,
    /// Script opening a pop-up over the page (see [`crate::scenario::popup_script`]
    /// and [`crate::scenario::open_form_script`]).
    pub popup: Option<String>,
}

/// What an [`Element`] is. The page script names kinds from [`Kind::ALL`], so
/// Rust and JavaScript spell them the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// An open pop-up (named "dialog") or one of its buttons.
    Dialog,
    Statusbar,
    /// One step of the status bar.
    Status,
    Activity,
    Message,
    /// A list cell of one of the first rows.
    Cell,
    Field,
    Label,
    Column,
    Button,
    Tab,
    /// A short visible text, on pages without fields (reports).
    Text,
    /// A kind this version does not know (e.g. from an older saved map).
    #[serde(other)]
    Unknown,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Dialog,
        Kind::Statusbar,
        Kind::Status,
        Kind::Activity,
        Kind::Message,
        Kind::Cell,
        Kind::Field,
        Kind::Label,
        Kind::Column,
        Kind::Button,
        Kind::Tab,
        Kind::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Dialog => "dialog",
            Kind::Statusbar => "statusbar",
            Kind::Status => "status",
            Kind::Activity => "activity",
            Kind::Message => "message",
            Kind::Cell => "cell",
            Kind::Field => "field",
            Kind::Label => "label",
            Kind::Column => "column",
            Kind::Button => "button",
            Kind::Tab => "tab",
            Kind::Text => "text",
            Kind::Unknown => "unknown",
        }
    }

    /// The known kind called `name`.
    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// [`ELEMENTS_JS`] with its kind names.
fn elements_js() -> String {
    let kinds: serde_json::Map<String, serde_json::Value> = Kind::ALL
        .iter()
        .map(|k| (k.name().to_string(), k.name().into()))
        .collect();
    ELEMENTS_JS.replace("__KINDS__", &serde_json::Value::Object(kinds).to_string())
}

/// Something visible on a screenshot, in the screenshot's own pixels: a field, its
/// label, a button, a list column, a tab, or (on pages without fields, such as
/// reports) a short visible text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub kind: Kind,
    /// Technical name when Odoo gives one (field, column, button), else empty.
    pub name: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Element {
    /// Where it is on the screenshot, in its pixels.
    pub fn rect(&self) -> excalidraw::Rect {
        excalidraw::Rect::new(self.x, self.y, self.w, self.h)
    }

    /// How an anchor names it: `kind:name`, or `kind:"text"` when it has no name.
    pub fn anchor(&self) -> crate::anchors::Anchor {
        let name = if self.name.is_empty() {
            format!("\"{}\"", self.text)
        } else {
            self.name.clone()
        };
        crate::anchors::Anchor::Of(self.kind, name)
    }
}

/// What a screenshot shows, and what could not be done for it.
#[derive(Debug, Clone, Default)]
pub struct Capture {
    pub map: Vec<Element>,
    pub problems: Vec<ShotProblem>,
}

/// Something a screen's scenario asked for that the screenshot does not show.
#[derive(Debug, Clone, PartialEq)]
pub enum ShotProblem {
    /// Odoo could not open the scenario's pop-up (`why`): the spec draws it instead.
    PopupFailed { page: String, why: String },
    /// Anything else, worded for the assistant.
    Other(String),
}

impl std::fmt::Display for ShotProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PopupFailed { page, why } => write!(
                f,
                "{page}: Odoo could not open the pop-up ({why}), so it is drawn beside the screen."
            ),
            Self::Other(text) => f.write_str(text),
        }
    }
}

/// Open `page` (a path like `/odoo/sales`) on the Odoo at `base_url`, log in as
/// admin/admin if asked to, wait for the view to render and save a PNG to `out`.
pub async fn screenshot(base_url: &str, page: &str, viewport: Viewport, out: &Path) -> Result<()> {
    screenshots(
        base_url,
        &[Shot {
            page: page.into(),
            viewport,
            out: out.into(),
            scenario: None,
            hide_chatter: false,
            want: Vec::new(),
        }],
    )
    .await
    .map(|_| ())
}

/// Capture several pages with one Chrome, logged in once, and map what is on each:
/// returns, per shot, the positions of its fields, labels, buttons and so on.
pub async fn screenshots(base_url: &str, shots: &[Shot]) -> Result<Vec<Capture>> {
    screenshots_prepared(base_url, shots, None).await
}

/// Scripts run in the logged-in page around the screenshots: `setup` prepares the
/// database and answers a JSON string, whose `pages` map placeholder pages (like
/// `model:x_matrix`) to real ones and whose `error` stops the shots; `undo` turns
/// that answer into a script that removes what was prepared. It always runs.
pub struct Prepare {
    pub setup: String,
    pub undo: fn(&str) -> String,
}

/// Like [`screenshots`], with the database prepared first and restored after.
pub async fn screenshots_prepared(
    base_url: &str,
    shots: &[Shot],
    prepare: Option<&Prepare>,
) -> Result<Vec<Capture>> {
    for shot in shots {
        let placeholder = prepare.is_some() && shot.page.starts_with("model:");
        ensure!(
            placeholder || (shot.page.starts_with('/') && !shot.page.starts_with("//")),
            "Give a path on the local Odoo starting with /, like /odoo/sales."
        );
    }
    let Some(first) = shots.first() else {
        return Ok(vec![]);
    };
    let profile = tempfile::tempdir().context("creating a browser profile")?;
    let config = BrowserConfig::builder()
        .new_headless_mode()
        .window_size(first.viewport.width, first.viewport.height)
        .viewport(ChromeViewport {
            width: first.viewport.width,
            height: first.viewport.height,
            ..ChromeViewport::default()
        })
        .user_data_dir(profile.path())
        .arg("--hide-scrollbars")
        .build()
        .map_err(|e| anyhow!("Chrome is not available: {e}"))?;
    let (mut browser, mut handler) = Browser::launch(config)
        .await
        .context("Could not start Chrome. Is Google Chrome or Chromium installed?")?;
    let events = tokio::spawn(async move { while handler.next().await.is_some() {} });

    let result = capture_all(&browser, base_url, shots, prepare).await;
    let _ = browser.close().await;
    let _ = browser.wait().await;
    events.abort();
    result
}

async fn capture_all(
    browser: &Browser,
    base_url: &str,
    shots: &[Shot],
    prepare: Option<&Prepare>,
) -> Result<Vec<Capture>> {
    // Log in through the login page once; the session cookie serves every page after.
    let first = match shots[0].page.as_str() {
        page if page.starts_with('/') => page,
        _ => "/web",
    };
    let login_url = format!("{base_url}/web/login?redirect={}", percent_encode(first));
    let tab = browser
        .new_page(login_url.as_str())
        .await
        .context("Could not open Odoo in Chrome.")?;
    // A dialog (an alert, "leave this page?") blocks Chrome until it is answered:
    // answer every one at once, so a page can never hang the screenshots.
    let mut dialogs = tab
        .event_listener::<EventJavascriptDialogOpening>()
        .await
        .context("Could not watch the page for dialogs.")?;
    let answering = tab.clone();
    tokio::spawn(async move {
        while dialogs.next().await.is_some() {
            let _ = answering
                .execute(HandleJavaScriptDialogParams::new(true))
                .await;
        }
    });
    tab.wait_for_navigation().await?;
    log_in_if_asked(&tab).await?;
    let Some(prepare) = prepare else {
        return capture_each(&tab, base_url, shots, &Default::default()).await;
    };
    wait_until_drawn(&tab).await;
    let answer = evaluate_settled(&tab, &prepare.setup)
        .await
        .context("Could not prepare the prototype on the database.")?
        .into_value::<String>()
        .unwrap_or_default();
    let parsed: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
    let result = match parsed["error"].as_str() {
        Some(error) => Err(anyhow!("Could not create the prototype: {error}")),
        None => {
            let pages = parsed["pages"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            capture_each(&tab, base_url, shots, &pages).await
        }
    };
    // Whatever happened, take the prototype away again.
    let undone = eval_string(&tab, &(prepare.undo)(&answer)).await;
    match (result, undone.as_str()) {
        (Ok(maps), "[]") => Ok(maps),
        (Ok(_), other) => Err(anyhow!(
            "The screenshots were taken but the prototype could not be fully removed: {other}"
        )),
        (Err(e), _) => Err(e),
    }
}

async fn capture_each(
    tab: &Page,
    base_url: &str,
    shots: &[Shot],
    pages: &std::collections::HashMap<String, String>,
) -> Result<Vec<Capture>> {
    let mut maps = Vec::with_capacity(shots.len());
    for shot in shots {
        let too_slow = || {
            anyhow!(
                "{} did not finish loading within {} s: leave it out or try another page.",
                shot.page,
                PAGE_TIMEOUT.as_secs()
            )
        };
        let staged = tokio::time::timeout(PAGE_TIMEOUT, stage(tab, shot, pages))
            .await
            .map_err(|_| too_slow())??;
        let capture = async {
            tokio::time::timeout(PAGE_TIMEOUT, capture_one(tab, base_url, shot, &staged))
                .await
                .map_err(|_| too_slow())?
        };
        let undo = async {
            let (Some(answer), Some(sc)) = (&staged.made, &shot.scenario) else {
                return None;
            };
            let script = crate::scenario::undo_script(&sc.model, answer);
            let said = tokio::time::timeout(UNDO_TIMEOUT, eval_string(tab, &script))
                .await
                .unwrap_or_default();
            crate::scenario::leftover(&said, &sc.model)
        };
        let (captured, leftover) = undo_after(capture, undo).await;
        let mut captured = captured.map_err(|e| match &leftover {
            Some(left) => e.context(left.clone()),
            None => e,
        })?;
        captured.problems.extend(leftover.map(ShotProblem::Other));
        maps.push(captured);
    }
    Ok(maps)
}

/// Run `capture`, then `undo` whatever its outcome: a scenario's record copy must
/// not stay in the database because the page failed or timed out.
async fn undo_after<T, U>(
    capture: impl std::future::Future<Output = Result<T>>,
    undo: impl std::future::Future<Output = U>,
) -> (Result<T>, U) {
    let result = capture.await;
    (result, undo.await)
}

/// The page to open for a shot, once its scenario (if any) made its record copy.
struct Staged {
    page: String,
    /// The scenario script's answer, naming the copy to remove afterwards.
    made: Option<String>,
    problem: Option<String>,
}

async fn stage(
    tab: &Page,
    shot: &Shot,
    pages: &std::collections::HashMap<String, String>,
) -> Result<Staged> {
    let mut page = match pages.get(&shot.page) {
        Some(real) => real.clone(),
        None if shot.page.starts_with("model:") => {
            bail!("{} is not one of the prototype's new models.", shot.page)
        }
        None => shot.page.clone(),
    };
    let mut made = None;
    let mut problem = None;
    if let Some(setup) = shot.scenario.as_ref().and_then(|s| s.setup.as_deref()) {
        let answer = evaluate_settled(tab, setup)
            .await
            .context("Could not prepare the record for this screen.")?
            .into_value::<String>()
            .unwrap_or_default();
        let parsed: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
        // A scenario that cannot run does not stop the spec: the screen is taken as
        // it is, and the answer says why.
        if let Some(error) = parsed["error"].as_str() {
            problem = Some(format!(
                "{}: shown as it is, the scenario could not run ({error}). Pick a record in a state that allows it, or leave the scenario out.",
                shot.page
            ));
        }
        if let Some(copy) = parsed["page"].as_str() {
            page = copy.to_string();
        }
        made = Some(answer);
    }
    Ok(Staged {
        page,
        made,
        problem,
    })
}

/// Open one page, wait for it, play the scenario's clicks, save its PNG and map
/// what is on it.
async fn capture_one(tab: &Page, base_url: &str, shot: &Shot, staged: &Staged) -> Result<Capture> {
    tab.execute(SetDeviceMetricsOverrideParams::new(
        shot.viewport.width,
        shot.viewport.height,
        1.0,
        false,
    ))
    .await
    .context("Could not size the browser window.")?;
    let mut problems: Vec<ShotProblem> = staged
        .problem
        .iter()
        .cloned()
        .map(ShotProblem::Other)
        .collect();
    open(tab, base_url, &staged.page)
        .await
        .with_context(|| format!("Could not open {} in Chrome.", shot.page))?;
    let scenario = shot.scenario.as_ref();
    if let Some(text) = scenario.and_then(|s| s.click.as_deref()) {
        if !click(tab, text).await {
            problems.push(ShotProblem::Other(format!(
                "{}: shown without clicking, there is no button or tab \"{text}\" on it.",
                shot.page
            )));
        }
    }
    if !shot.want.is_empty() {
        open_wanted_tab(tab, &shot.want).await;
    }
    if let Some(js) = scenario.and_then(|s| s.popup.as_deref()) {
        let opened = eval_string(tab, js).await;
        if opened == "ok" {
            tokio::time::sleep(Duration::from_millis(600)).await;
        } else {
            problems.push(ShotProblem::PopupFailed {
                page: shot.page.clone(),
                why: opened,
            });
        }
    }
    if shot.hide_chatter {
        let _ = evaluate_settled(tab, HIDE_CHATTER_JS).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let map = take_settled(tab, shot).await?;
    Ok(Capture { map, problems })
}

/// Go to `page` and wait until Odoo has drawn it, logging in again if asked.
async fn open(tab: &Page, base_url: &str, page: &str) -> Result<()> {
    // A page with a #part (Settings of one app) on the page already open would be
    // a jump inside it, which never "loads": start from a blank page.
    if page.contains('#') {
        let _ = tab.goto("about:blank").await;
    }
    tab.goto(format!("{base_url}{page}")).await?;
    tab.wait_for_navigation().await?;
    // The session may have expired: then this page is the login form.
    log_in_if_asked(tab).await?;
    wait_until_drawn(tab).await;
    Ok(())
}

/// Click the button or tab showing `text`; whether there was one.
async fn click(tab: &Page, text: &str) -> bool {
    let clicked = eval_string(tab, &crate::scenario::click_script(text)).await == "ok";
    if clicked {
        tokio::time::sleep(Duration::from_millis(800)).await;
        wait_until_drawn(tab).await;
    }
    clicked
}

/// Open the notebook tab holding the wanted fields, when they are not on the open one.
async fn open_wanted_tab(tab: &Page, want: &[String]) {
    if eval_string(tab, &open_tab_js(want)).await == "opened" {
        tokio::time::sleep(Duration::from_millis(500)).await;
        wait_until_drawn(tab).await;
    }
}

/// Save the PNG and map what is on it. Positions are read just before and after the
/// screenshot: if the page moved in between (a pop-up still opening, the chatter
/// loading), wait and take both again, so outlines land on what the picture shows.
async fn take_settled(tab: &Page, shot: &Shot) -> Result<Vec<Element>> {
    let script = elements_js();
    let elements = || async {
        serde_json::from_str::<Vec<Element>>(&eval_string(tab, &script).await).unwrap_or_default()
    };
    let mut found = Vec::new();
    for attempt in 0..3 {
        let before = elements().await;
        // Only down to the lowest thing on the page: a short list or form leaves no
        // big empty area under it.
        let height = content_height(&before, shot.viewport.height);
        let png = tab
            .screenshot(
                ScreenshotParams::builder()
                    .format(CaptureScreenshotFormat::Png)
                    .clip(chromiumoxide::cdp::browser_protocol::page::Viewport {
                        x: 0.0,
                        y: 0.0,
                        width: f64::from(shot.viewport.width),
                        height,
                        scale: 1.0,
                    })
                    .build(),
            )
            .await
            .context("Chrome could not take the screenshot.")?;
        std::fs::write(&shot.out, png)
            .with_context(|| format!("Could not save {}.", shot.out.display()))?;
        found = elements().await;
        if same_places(&before, &found) || attempt == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
        wait_until_drawn(tab).await;
    }
    Ok(found)
}

/// Script opening the first notebook tab that shows a wanted field missing from the
/// open one; answers "opened" or "none". Tabs are tried in order, and left on the
/// first one that has it (or back on the first tab when none does).
fn open_tab_js(want: &[String]) -> String {
    let names = serde_json::to_string(want).unwrap_or_else(|_| "[]".into());
    format!(
        "(async () => {{ const want = {names}; \
         const on = (n) => document.querySelector('.o_field_widget[name=\"' + n + '\"], div[name=\"' + n + '\"]'); \
         const missing = want.filter((n) => !on(n)); \
         if (!missing.length) return 'none'; \
         const there = () => missing.some(on); \
         const tabs = [...document.querySelectorAll('.o_notebook .nav-link')]; \
         const first = tabs.find((t) => t.classList.contains('active')); \
         for (const t of tabs) {{ t.click(); await new Promise((r) => setTimeout(r, 250)); if (there()) return 'opened'; }} \
         if (first) first.click(); return 'none'; }})()"
    )
}

/// How tall the screenshot needs to be: the lowest element plus a margin, at least
/// a third of the window, at most all of it.
pub fn content_height(elements: &[Element], window: u32) -> f64 {
    let window = f64::from(window);
    let lowest = elements.iter().map(|e| e.y + e.h).fold(0.0, f64::max);
    if lowest <= 0.0 {
        return window;
    }
    (lowest + 60.0).clamp(window / 3.0, window)
}

/// The same things at the same places (within 2 pixels).
fn same_places(a: &[Element], b: &[Element]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| {
            p.kind == q.kind
                && p.name == q.name
                && (p.x - q.x).abs() <= 2.0
                && (p.y - q.y).abs() <= 2.0
                && (p.w - q.w).abs() <= 2.0
                && (p.h - q.h).abs() <= 2.0
        })
}

/// A script's string answer; empty when it failed or answered something else.
async fn eval_string(tab: &Page, js: &str) -> String {
    evaluate_settled(tab, js)
        .await
        .ok()
        .and_then(|r| r.into_value().ok())
        .unwrap_or_default()
}

/// Run a script in the page. While a page is being replaced (a redirect right after
/// it loaded), Chrome answers "Cannot find context": wait a moment and ask again.
async fn evaluate_settled(tab: &Page, js: &str) -> Result<chromiumoxide::js::EvaluationResult> {
    let started = Instant::now();
    loop {
        match tab.evaluate(js).await {
            Ok(result) => return Ok(result),
            Err(e) if started.elapsed() < RENDER_TIMEOUT && e.to_string().contains("context") => {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Err(e) => return Err(e.into()),
        }
    }
}

async fn log_in_if_asked(tab: &Page) -> Result<()> {
    // Fill and submit the login form directly: clicking fields depends on layout and
    // fails on Odoo's real login page. The form carries its own CSRF token.
    let submitted = evaluate_settled(tab, LOGIN_JS)
        .await?
        .into_value::<bool>()
        .unwrap_or(false);
    if submitted {
        tab.wait_for_navigation().await?;
    }
    Ok(())
}

async fn wait_until_drawn(tab: &Page) {
    let started = Instant::now();
    while started.elapsed() < RENDER_TIMEOUT {
        let ready = tab
            .evaluate(READY_JS)
            .await
            .ok()
            .and_then(|r| r.into_value::<bool>().ok());
        if ready == Some(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    tokio::time::sleep(SETTLE).await;
}

/// Encode everything except unreserved URL characters.
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_undo_runs_after_a_failed_or_timed_out_capture() {
        let failed = async { Err::<(), _>(anyhow!("page did not load")) };
        let (result, undone) = undo_after(failed, async { true }).await;
        assert!(result.is_err());
        assert!(undone);

        let slow = async {
            tokio::time::timeout(Duration::from_millis(10), std::future::pending::<()>())
                .await
                .map_err(|_| anyhow!("too slow"))
        };
        let (result, undone) = undo_after(slow, async { true }).await;
        assert!(result.is_err());
        assert!(undone);
    }

    fn at(y: f64, h: f64) -> Element {
        Element {
            kind: Kind::Field,
            name: String::new(),
            text: String::new(),
            x: 0.0,
            y,
            w: 10.0,
            h,
        }
    }

    #[test]
    fn the_page_script_names_every_kind_as_rust_reads_it() {
        let js = elements_js();
        assert!(!js.contains("__KINDS__"));
        for kind in Kind::ALL {
            let name = kind.name();
            assert!(js.contains(&format!("\"{name}\":\"{name}\"")), "{name}");
            let parsed: Kind = serde_json::from_str(&format!("\"{name}\"")).unwrap();
            assert_eq!(parsed, kind);
        }
    }

    #[test]
    fn a_short_page_is_cropped_under_its_content() {
        assert_eq!(
            content_height(&[at(100.0, 20.0), at(400.0, 40.0)], 900),
            500.0
        );
        assert_eq!(
            content_height(&[at(10.0, 10.0)], 900),
            300.0,
            "at least a third"
        );
        assert_eq!(
            content_height(&[at(880.0, 40.0)], 900),
            900.0,
            "at most the window"
        );
        assert_eq!(content_height(&[], 900), 900.0, "nothing known: all of it");
    }
}
