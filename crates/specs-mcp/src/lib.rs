//! MCP server giving the assistant tools to edit one session's diagram
//! (`<session>/spec.excalidraw`). Claude Code starts it per chat turn.

pub mod anchors;
pub mod browser;
pub mod graph;
mod options;
pub mod plan;
pub mod proto;
pub mod scenario;

pub use options::{parse_args, Options};

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, ensure, Context, Result};
use browser::{Element, Shot, Viewport};
use excalidraw::{Color, Placement, Scene, Target};
use odoo_runtime::runtime::{session_database, set_session_database, Runtime};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;

pub const SCENE_FILE: &str = "spec.excalidraw";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddBox {
    /// Text shown in the box. Use \n for line breaks.
    pub label: String,
    /// Left position. Leave out x and y to place the box below the existing content.
    pub x: Option<f64>,
    /// Top position.
    pub y: Option<f64>,
    /// Width in pixels. Leave out to fit the label.
    pub width: Option<f64>,
    /// Height in pixels. Leave out to fit the label.
    pub height: Option<f64>,
    /// One of: gray, blue, green, yellow, red, purple.
    pub color: Option<String>,
    /// Id of the frame (screen) this box belongs to.
    pub frame_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddText {
    pub text: String,
    /// Screenshot to write on (e.g. a new field's label where it will appear). With it,
    /// x and y are pixels of that PNG file; without it, canvas coordinates.
    pub image_id: Option<String>,
    /// With image_id: something on the screenshot to place the text by, as listed by
    /// odoo_screenshots (e.g. "label:validity_date"), instead of x and y.
    pub anchor: Option<String>,
    /// Where the text goes relative to the anchor: "below" (default), "right" or "above".
    pub place: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Default 20. Use 28-36 for titles.
    pub font_size: Option<f64>,
    /// One of: gray, blue, green, yellow, red, purple. Use red for annotations
    /// (what is new or changes); leave out for normal text.
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddPointer {
    /// Id of the note (usually a red text) the arrow starts from.
    pub from_id: String,
    /// Screenshot the arrow points into. With it, x and y are pixels of that PNG file
    /// (as you see the image when you open it); without it, canvas coordinates.
    pub image_id: Option<String>,
    /// With image_id: what to point at, as listed by odoo_screenshots (e.g.
    /// "validity_date", "button:action_confirm", "Expiration"), instead of x and y.
    pub anchor: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Default red.
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddHighlight {
    /// Screenshot the outline is drawn on. With it, x, y, width and height are pixels
    /// of that PNG file; without it, canvas coordinates.
    pub image_id: Option<String>,
    /// With image_id: what to outline, as listed by odoo_screenshots (e.g.
    /// "validity_date", "row:validity_date" for the field with its label), instead of
    /// x, y, width and height.
    pub anchor: Option<String>,
    /// Left of the outlined area.
    pub x: Option<f64>,
    /// Top of the outlined area.
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// Default red.
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddArrow {
    /// Id of the element the arrow starts from.
    pub from_id: String,
    /// Id of the element the arrow points to.
    pub to_id: String,
    /// Short text on the arrow, e.g. "creates".
    pub label: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddFrame {
    /// Name shown above the frame, e.g. "Sales order form".
    pub name: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddImage {
    /// PNG file inside the session folder, e.g. "screenshots/sale_order.png".
    pub path: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Display width; the height follows the image proportions.
    pub width: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetText {
    /// Id of a text, box, arrow or frame.
    pub id: String,
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MoveElement {
    pub id: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteElements {
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OdooModel {
    /// Technical model name, e.g. "stock.picking".
    pub model: String,
    /// Fields to describe fully (type, relation, label, computed, choices, module).
    #[serde(default)]
    pub fields: Vec<String>,
    /// Odoo version; the session's version when left out.
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct WhereUsed {
    /// A field or method name, e.g. "scheduled_date" or "button_validate".
    pub name: String,
    /// The model it belongs to, to list the modules defining or overriding it.
    #[serde(default)]
    pub model: Option<String>,
    /// Odoo version; the session's version when left out.
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Screenshots {
    /// Odoo version, e.g. "19.0". When the session already has a database (the user's
    /// choice, or the one its first screenshots used), that database's version is used.
    pub version: String,
    /// Technical names of the modules the pages need, e.g. ["sale_management", "stock"];
    /// missing ones are installed.
    pub modules: Vec<String>,
    /// Every page you need, taken in one go.
    pub pages: Vec<PageShot>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PageShot {
    /// Path on the local Odoo, e.g. "/odoo/sales/3" or "/report/html/sale.report_saleorder/3".
    pub page: String,
    /// Short file name for the screenshot, e.g. "quotation_form".
    pub name: String,
    /// Browser width in pixels (default 1440).
    pub width: Option<u32>,
    /// Browser height in pixels (default 900).
    pub height: Option<u32>,
    /// Set by spec_build from a screen's scenario; not part of the tool's input.
    #[serde(skip)]
    #[schemars(skip)]
    pub scenario: Option<browser::ShotScenario>,
    /// Set by spec_build when no note points into the chatter.
    #[serde(skip)]
    #[schemars(skip)]
    pub hide_chatter: bool,
    /// Set by spec_build: the part of the prototype this screen's model shows.
    #[serde(skip)]
    #[schemars(skip)]
    pub prototype: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct DiagramServer {
    session_dir: PathBuf,
    /// One edit at a time: each tool reads, changes and writes the whole file.
    lock: Arc<tokio::sync::Mutex<()>>,
    /// Builds of the spec in this turn: after the second, small issues are listed
    /// without asking for another build (each one re-takes every screenshot).
    builds: Arc<std::sync::atomic::AtomicUsize>,
    /// Local Odoo for screenshots; `None` when screenshots are not enabled.
    runtime: Option<Arc<Runtime>>,
    /// Create screenshot databases with Odoo demo data (realistic records).
    demo_data: bool,
}

impl DiagramServer {
    pub fn new(session_dir: impl Into<PathBuf>) -> Self {
        Self {
            session_dir: session_dir.into(),
            lock: Arc::default(),
            builds: Arc::default(),
            runtime: None,
            demo_data: true,
        }
    }

    /// Enable Odoo screenshots through this runtime.
    pub fn with_runtime(mut self, runtime: Runtime) -> Self {
        self.runtime = Some(Arc::new(runtime));
        self
    }

    /// Whether screenshot databases load Odoo demo data (default true).
    pub fn with_demo_data(mut self, demo_data: bool) -> Self {
        self.demo_data = demo_data;
        self
    }
}

#[tool_router]
impl DiagramServer {
    #[tool(
        description = "List the elements of the diagram (ids, kinds, texts, positions, sizes). Call this before changing existing elements."
    )]
    async fn diagram_summary(&self) -> CallToolResult {
        let _guard = self.lock.lock().await;
        reply(
            self.load()
                .and_then(|scene| Ok(serde_json::to_string_pretty(&scene.summary())?)),
        )
    }

    #[tool(
        description = "Add a box with a label, e.g. a model, a screen part or a step. Returns its id."
    )]
    async fn diagram_add_box(&self, Parameters(p): Parameters<AddBox>) -> CallToolResult {
        self.edit(|scene| {
            let color = p.color.as_deref().map(parse_color).transpose()?;
            let size = match (p.width, p.height) {
                (Some(w), Some(h)) => Some((w, h)),
                (None, None) => None,
                _ => bail!("Give both width and height, or neither."),
            };
            let id = scene.add_box(
                &unescape(&p.label),
                Placement { x: p.x, y: p.y },
                size,
                color,
                p.frame_id.as_deref(),
            )?;
            let (w, h) = scene.size_of(&id).unwrap_or_default();
            // The box may be taller than asked (to fit its label): say so for the layout.
            Ok(format!(
                "Added box {id} ({w}x{h}).{}",
                overlap_note(scene, &id)
            ))
        })
        .await
    }

    #[tool(
        description = "Add free text such as a title, a short explanation or a red annotation note. Returns its id."
    )]
    async fn diagram_add_text(&self, Parameters(p): Parameters<AddText>) -> CallToolResult {
        self.edit(|scene| {
            let color = p.color.as_deref().map(parse_color).transpose()?;
            let at = match (&p.image_id, &p.anchor, p.x, p.y) {
                (Some(image), Some(anchor), _, _) => {
                    let area = self.anchor_area(scene, image, anchor)?;
                    let (x, y) = match p.place.as_deref().unwrap_or("below") {
                        "below" => (area.x, area.y + area.h + 8.0),
                        "right" => (area.x + area.w + 12.0, area.y),
                        "above" => (area.x, area.y - 30.0),
                        other => bail!("place must be below, right or above, not \"{other}\"."),
                    };
                    let (x, y) = scene.resolve(&target(Some(image.clone()), x, y))?;
                    Placement {
                        x: Some(x),
                        y: Some(y),
                    }
                }
                (None, Some(_), _, _) => bail!("Give image_id with anchor."),
                (Some(image), None, Some(x), Some(y)) => {
                    let (x, y) = scene.resolve(&target(Some(image.clone()), x, y))?;
                    Placement {
                        x: Some(x),
                        y: Some(y),
                    }
                }
                (Some(_), None, _, _) => bail!("Give an anchor, or x and y, with image_id."),
                (None, None, x, y) => Placement { x, y },
            };
            let id = scene.add_text(&unescape(&p.text), at, p.font_size, color);
            // It may have been moved down so as not to cover another text: say where.
            let at = scene
                .summary()
                .into_iter()
                .find(|e| e.id == id)
                .map(|e| format!(" at ({}, {})", e.x, e.y))
                .unwrap_or_default();
            Ok(format!("Added text {id}{at}.{}", overlap_note(scene, &id)))
        })
        .await
    }

    #[tool(
        description = "Draw an annotation arrow from a note to a spot, e.g. the field on a screenshot the note talks about. Give image_id to use the screenshot's own pixel coordinates. Returns its id."
    )]
    async fn diagram_add_pointer(&self, Parameters(p): Parameters<AddPointer>) -> CallToolResult {
        self.edit(|scene| {
            let color = p.color.as_deref().map(parse_color).transpose()?;
            let (x, y) = match (&p.image_id, &p.anchor, p.x, p.y) {
                (Some(image), Some(anchor), _, _) => {
                    // The tip lands on the right edge, half way down: notes sit on the right.
                    let a = self.anchor_area(scene, image, anchor)?;
                    (a.x + a.w, a.y + a.h / 2.0)
                }
                (None, Some(_), _, _) => bail!("Give image_id with anchor."),
                (_, None, Some(x), Some(y)) => (x, y),
                _ => bail!("Give an anchor (with image_id), or x and y."),
            };
            let target = target(p.image_id, x, y);
            let id = scene.add_pointer(&p.from_id, &target, color)?;
            Ok(format!("Added pointer {id}."))
        })
        .await
    }

    #[tool(
        description = "Outline (no fill) part of a screenshot or of the canvas, to mark what is new, hidden or changed. Give image_id to use the screenshot's own pixel coordinates. Returns its id."
    )]
    async fn diagram_add_highlight(
        &self,
        Parameters(p): Parameters<AddHighlight>,
    ) -> CallToolResult {
        self.edit(|scene| {
            let color = p.color.as_deref().map(parse_color).transpose()?;
            let (x, y, w, h) = match (&p.image_id, &p.anchor, p.x, p.y, p.width, p.height) {
                (Some(image), Some(anchor), ..) => {
                    // A little room around it, so the outline does not cut the text.
                    let a = self.anchor_area(scene, image, anchor)?;
                    (a.x - 4.0, a.y - 4.0, a.w + 8.0, a.h + 8.0)
                }
                (None, Some(_), ..) => bail!("Give image_id with anchor."),
                (_, None, Some(x), Some(y), Some(w), Some(h)) => (x, y, w, h),
                _ => bail!("Give an anchor (with image_id), or x, y, width and height."),
            };
            let target = target(p.image_id, x, y);
            let id = scene.add_highlight(&target, (w, h), color)?;
            Ok(format!("Added highlight {id}."))
        })
        .await
    }

    #[tool(
        description = "Connect two elements with an arrow, optionally labelled. Returns its id."
    )]
    async fn diagram_add_arrow(&self, Parameters(p): Parameters<AddArrow>) -> CallToolResult {
        self.edit(|scene| {
            let label = p.label.as_deref().map(unescape);
            let id = scene.add_arrow(&p.from_id, &p.to_id, label.as_deref())?;
            Ok(format!("Added arrow {id}."))
        })
        .await
    }

    #[tool(
        description = "Add a named frame grouping one screen or one part of the spec. Returns its id."
    )]
    async fn diagram_add_frame(&self, Parameters(p): Parameters<AddFrame>) -> CallToolResult {
        self.edit(|scene| {
            let id = scene.add_frame(
                &unescape(&p.name),
                Placement { x: p.x, y: p.y },
                (p.width, p.height),
            );
            Ok(format!("Added frame {id}."))
        })
        .await
    }

    #[tool(
        description = "Place a PNG from the session folder (e.g. a screenshot) on the diagram. Returns its id."
    )]
    async fn diagram_add_image(&self, Parameters(p): Parameters<AddImage>) -> CallToolResult {
        let png = match self.session_file(&p.path) {
            Ok(path) => fs::read(&path).with_context(|| format!("Could not read {}.", p.path)),
            Err(e) => Err(e),
        };
        self.edit(|scene| {
            let id = scene.add_image(&png?, Placement { x: p.x, y: p.y }, p.width)?;
            // So anchors can find what is on it later.
            scene.set_source(&id, &p.path)?;
            Ok(format!("Added image {id}."))
        })
        .await
    }

    #[tool(description = "Change the text of a text, box label, arrow label or frame name.")]
    async fn diagram_set_text(&self, Parameters(p): Parameters<SetText>) -> CallToolResult {
        self.edit(|scene| {
            scene.set_text(&p.id, &unescape(&p.text))?;
            Ok(format!(
                "Changed the text of {}.{}",
                p.id,
                overlap_note(scene, &p.id)
            ))
        })
        .await
    }

    #[tool(description = "Move an element (its label, frame content and arrows follow).")]
    async fn diagram_move(&self, Parameters(p): Parameters<MoveElement>) -> CallToolResult {
        self.edit(|scene| {
            scene.move_to(&p.id, p.x, p.y)?;
            Ok(format!("Moved {}.{}", p.id, overlap_note(scene, &p.id)))
        })
        .await
    }

    #[tool(
        description = "Take screenshots of pages of a fresh local Odoo database (no customer data), \
logged in as admin, all in one go: ask for every page you need in one call. They are saved in the \
session's screenshots folder. The answer lists, per screenshot, what is on it (fields, labels, \
buttons, columns, tabs; texts on reports) with names you can use as `anchor` in \
diagram_add_highlight, diagram_add_pointer and diagram_add_text. The first call for a version and \
module set creates the database, which can take several minutes. Place each image with \
diagram_add_image."
    )]
    async fn odoo_screenshots(&self, Parameters(p): Parameters<Screenshots>) -> CallToolResult {
        reply(self.take_screenshots(p).await)
    }

    #[tool(
        description = "Everything Odoo has on a model, in one step, from the whole source of the \
session's version (all modules, Community and Enterprise): the fields each module adds, the \
statuses, the buttons of its views, and the methods several modules override. Give `fields` to get \
their full details. Use it instead of searching the source for a model's fields and buttons."
    )]
    async fn odoo_model(&self, Parameters(p): Parameters<OdooModel>) -> CallToolResult {
        reply(
            self.graph(p.version.as_deref())
                .and_then(|g| graph::model_text(&g, &p.model, &p.fields)),
        )
    }

    #[tool(
        description = "Where a field or method name is used across all modules of the session's \
version: the modules defining or overriding it (give `model`), and the code and views using it. \
Use it to find what else a change touches (impact, edge cases), instead of searching the source."
    )]
    async fn odoo_where_used(&self, Parameters(p): Parameters<WhereUsed>) -> CallToolResult {
        reply(
            self.graph(p.version.as_deref())
                .and_then(|g| graph::uses_text(&g, &p.name, p.model.as_deref())),
        )
    }

    #[tool(
        description = "Build the whole spec diagram from one plan: title, need, business context, \
numbered sections (as_is / to_be / config) with real Odoo screens, red notes pointing at what they \
are about, new fields drawn where they will appear, dashed links between screens, and test cases. \
Every screenshot is taken in one go and everything is laid out for you, so nothing overlaps. \
Calling it again replaces what it built before (hand-made elements stay): to change the spec, \
send the corrected plan. Anchors are names on the screen such as \"validity_date\", \
\"button:action_confirm\", \"row:validity_date\", \"column:product_id\" or a visible text."
    )]
    async fn spec_build(&self, Parameters(p): Parameters<plan::SpecPlan>) -> CallToolResult {
        reply(self.build_spec(p).await)
    }

    #[tool(
        description = "Take the plan's screens (the same plan spec_build takes; notes may still \
be empty) and list what is on each: the exact labels, buttons, columns and tabs to point at. \
Call it first, then write notes and links only with what it lists. Screens are reused while \
they do not change, so spec_build afterwards does not take them again."
    )]
    async fn spec_prepare(&self, Parameters(p): Parameters<plan::SpecPlan>) -> CallToolResult {
        reply(self.prepare_spec(p).await)
    }

    #[tool(description = "Delete elements, with their labels and attached arrows.")]
    async fn diagram_delete(&self, Parameters(p): Parameters<DeleteElements>) -> CallToolResult {
        self.edit(|scene| {
            let n = scene.delete(&p.ids)?;
            Ok(format!("Deleted {n} elements."))
        })
        .await
    }
}

impl DiagramServer {
    async fn take_screenshots(&self, p: Screenshots) -> Result<String> {
        let (mut answer, taken) = self.shoot(&p.version, &p.modules, &p.pages, None).await?;
        for (stem, shot, map) in &taken {
            answer.push_str(&format!(
                "\nscreenshots/{stem}.png ({}x{}) of {}:\n{}\n",
                shot.viewport.width,
                shot.viewport.height,
                shot.page,
                describe(map)
            ));
        }
        Ok(answer)
    }

    /// Take the pages on the session's database (started if needed) and save each
    /// PNG with the map of what is on it. Returns a header naming the database, and
    /// per page its file stem, shot and map.
    async fn shoot(
        &self,
        version: &str,
        modules: &[String],
        pages: &[PageShot],
        prepare: Option<&browser::Prepare>,
    ) -> Result<(String, Vec<(String, Shot, Vec<Element>)>)> {
        ensure!(!pages.is_empty(), "Give at least one page.");
        let files: Vec<String> = pages
            .iter()
            .map(|page| file_stem(&page.name))
            .collect::<Result<_>>()?;
        // A screen already taken with exactly the same inputs is reused: only the
        // screens that changed are taken again (and Odoo is not even started when
        // none did).
        let (key_version, key_modules) = (version.to_string(), modules.to_vec());
        let keys: Vec<String> = pages
            .iter()
            .map(|p| self.shot_key(version, modules, p))
            .collect();
        let cached: Vec<Option<(Shot, Vec<Element>)>> = pages
            .iter()
            .zip(&files)
            .zip(&keys)
            .map(|((page, stem), key)| self.cached_shot(page, stem, key))
            .collect();
        if cached.iter().all(Option::is_some) {
            let database = session_database(&self.session_dir).unwrap_or_default();
            let header = format!(
                "Odoo screens unchanged since last taken ({database}). Place each with diagram_add_image; point at what is on it with `anchor`.\n"
            );
            let taken = files
                .into_iter()
                .zip(cached.into_iter().flatten())
                .map(|(stem, (shot, map))| (stem, shot, map))
                .collect();
            return Ok((header, taken));
        }
        let runtime = self
            .runtime
            .clone()
            .context("Odoo screenshots are not available: the local Odoo runtime is not set up.")?;
        // The version the user chose for the session wins over the one the AI asked for.
        let asked = session_version(&self.session_dir).unwrap_or_else(|| version.to_string());
        let (modules, demo_data) = (modules.to_vec(), self.demo_data);
        let session_dir = self.session_dir.clone();
        let (running, version, chosen) = tokio::task::spawn_blocking(move || {
            // The session's database, when it has one that still exists; otherwise
            // one of the version (made when there is none), which the session keeps.
            let chosen = session_database(&session_dir)
                .filter(|name| runtime.databases().is_ok_and(|all| all.contains(name)));
            let (database, version) = match &chosen {
                Some(name) => {
                    let info = runtime.database_info(name)?;
                    runtime.install_missing(name, &modules)?;
                    let version = if info.version.is_empty() {
                        asked
                    } else {
                        info.version
                    };
                    (name.clone(), version)
                }
                None => {
                    let name = runtime.database_for_version(&asked, &modules, demo_data)?;
                    set_session_database(&session_dir, Some(&name))?;
                    (name, asked)
                }
            };
            let _ = runtime.touch_database(&database);
            let running = runtime.ensure_running(&version, &database)?;
            anyhow::Ok((running, version, chosen.is_some()))
        })
        .await
        .context("starting Odoo")??;

        fs::create_dir_all(self.session_dir.join("screenshots"))?;
        let all: Vec<Shot> = pages
            .iter()
            .zip(&files)
            .map(|(page, stem)| self.shot_of(page, stem))
            .collect();
        let stale: Vec<Shot> = all
            .iter()
            .zip(&cached)
            .filter(|(_, c)| c.is_none())
            .map(|(s, _)| s.clone())
            .collect();
        let mut fresh = browser::screenshots_prepared(&running.url(), &stale, prepare)
            .await?
            .into_iter();

        let whose = if chosen {
            "the session's database, chosen by the user"
        } else {
            "a database of that version, picked automatically"
        };
        let header = format!(
            "Odoo {version} ({whose}: {}). Place each with diagram_add_image; point at what is on it with `anchor`.\n",
            running.database
        );
        let mut taken = Vec::new();
        for (((shot, stem), page), old) in all.into_iter().zip(files).zip(pages).zip(cached) {
            let map = match old {
                Some((_, map)) => map,
                None => {
                    let map = fresh.next().context("A screenshot is missing.")?;
                    write_atomic(
                        &self.session_dir.join(format!("screenshots/{stem}.json")),
                        serde_json::to_string(&map)?.as_bytes(),
                    )?;
                    // The key is written after the database is known (first time).
                    write_atomic(
                        &self.session_dir.join(format!("screenshots/{stem}.key")),
                        self.shot_key(&key_version, &key_modules, page).as_bytes(),
                    )?;
                    map
                }
            };
            taken.push((stem, shot, map));
        }
        Ok((header, taken))
    }

    /// Everything a screenshot depends on, hashed.
    fn shot_key(&self, version: &str, modules: &[String], page: &PageShot) -> String {
        use std::hash::{Hash, Hasher};
        let version = session_version(&self.session_dir).unwrap_or_else(|| version.to_string());
        let key = serde_json::json!([
            page.page,
            page.width,
            page.height,
            page.scenario,
            page.hide_chatter,
            page.prototype,
            modules,
            version,
            session_database(&self.session_dir),
        ]);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.to_string().hash(&mut h);
        format!("{:016x}", h.finish())
    }

    /// What is on the screen saved last time, when it was taken with the same key.
    fn cached_shot(&self, page: &PageShot, stem: &str, key: &str) -> Option<(Shot, Vec<Element>)> {
        let dir = self.session_dir.join("screenshots");
        if fs::read_to_string(dir.join(format!("{stem}.key"))).ok()? != key
            || !dir.join(format!("{stem}.png")).exists()
        {
            return None;
        }
        let map = serde_json::from_str(&fs::read_to_string(dir.join(format!("{stem}.json"))).ok()?)
            .ok()?;
        Some((self.shot_of(page, stem), map))
    }

    fn shot_of(&self, page: &PageShot, stem: &str) -> Shot {
        Shot {
            page: page.page.clone(),
            viewport: Viewport {
                width: page.width.unwrap_or(1440).clamp(320, 3840),
                height: page.height.unwrap_or(900).clamp(240, 2160),
            },
            out: self.session_dir.join(format!("screenshots/{stem}.png")),
            scenario: page.scenario.clone(),
            hide_chatter: page.hide_chatter,
        }
    }

    /// The knowledge graph of `version` (the session's when left out), built from its
    /// source the first time.
    fn graph(&self, version: Option<&str>) -> Result<serde_json::Value> {
        let runtime = self
            .runtime
            .clone()
            .context("The Odoo source is not available: the local Odoo runtime is not set up.")?;
        let version = version
            .map(String::from)
            .or_else(|| session_version(&self.session_dir))
            .context("Which Odoo version? Give `version`, e.g. \"19.0\".")?;
        let path = graph::ensure(
            &runtime.source_dir(&version),
            &runtime.source_dirs_for(&version),
        )?;
        graph::load(&path)
    }

    /// Take (or reuse) every screen of the plan and list what is on each, without
    /// drawing: the labels and names to point at, read from the real screens.
    async fn prepare_spec(&self, mut p: plan::SpecPlan) -> Result<String> {
        let (database, shots) = self.plan_shots(&mut p).await?;
        let mut answer = format!("Screens ready ({database}). Point notes and links only at what is listed, copied as is:\n");
        for s in plan::screens(&p) {
            if let Some(shot) = shots.get(&s.name) {
                answer.push_str(&format!(
                    "\n{} has: {}\n",
                    s.name,
                    anchors::available(&shot.map)
                ));
            }
        }
        Ok(answer)
    }

    /// Take every screen of the plan, reusing those that did not change. What notes
    /// point at by name but is hidden on its screen (optional, invisible, only for a
    /// group) is made visible, as Studio would, and its screens taken again.
    async fn plan_shots(
        &self,
        p: &mut plan::SpecPlan,
    ) -> Result<(String, std::collections::HashMap<String, plan::ShotData>)> {
        plan::auto_prototype(p);
        let reveals_path = self.session_dir.join("screenshots/reveals.json");
        let mut revealed: Vec<proto::ProtoShow> = fs::read_to_string(&reveals_path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let shown = |p: &mut plan::SpecPlan, shows: &[proto::ProtoShow]| {
            let proto = p.prototype.get_or_insert_with(Default::default);
            for s in shows {
                if !proto.shows.contains(s) {
                    proto.shows.push(s.clone());
                }
            }
        };
        shown(p, &revealed);
        let mut result = self.take_plan(p).await?;
        let more: Vec<proto::ProtoShow> = plan::hidden_to_reveal(p, &result.1)
            .into_iter()
            .filter(|s| !revealed.contains(s))
            .collect();
        if !more.is_empty() {
            revealed.extend(more);
            fs::create_dir_all(self.session_dir.join("screenshots"))?;
            write_atomic(&reveals_path, serde_json::to_string(&revealed)?.as_bytes())?;
            shown(p, &revealed);
            result = self.take_plan(p).await?;
        }
        Ok(result)
    }

    /// Take every screen of the plan in one go, then lay the whole spec out.
    async fn build_spec(&self, mut p: plan::SpecPlan) -> Result<String> {
        let (database, shots) = self.plan_shots(&mut p).await?;
        plan::validate(&p)?;
        let _guard = self.lock.lock().await;
        let mut scene = self.load()?;
        let mut report = plan::build(&mut scene, &p, &shots)?;
        // What a screenshot could not do (a scenario that failed) comes back as a warning.
        for shot in shots.values() {
            report.warnings.extend(
                shot.map
                    .iter()
                    .filter(|e| e.kind == "warning")
                    .map(|e| e.text.clone()),
            );
        }
        write_atomic(&self.scene_path(), scene.to_json().as_bytes())?;
        let mut answer = format!("Built the spec: {} elements.", report.elements);
        if !database.is_empty() {
            answer.push_str(&format!(" Screens from {database}."));
        }
        let builds = self
            .builds
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        if report.warnings.is_empty() {
            answer.push_str(" Nothing overlaps and every note found its target.");
        } else if builds >= 2 {
            answer.push_str("\nDone: no need to build again. Small things left, for your answer to mention if they matter:\n");
            for w in &report.warnings {
                answer.push_str(&format!("- {w}\n"));
            }
        } else {
            answer.push_str("\nFix these, then call spec_build again with the corrected plan:\n");
            for w in &report.warnings {
                answer.push_str(&format!("- {w}\n"));
            }
            // Help with the anchor names, only for the screens a warning is about,
            // each thing once.
            for (name, shot) in &shots {
                if report.warnings.iter().any(|w| w.contains(name.as_str())) {
                    answer.push_str(&format!(
                        "\n{name} has: {}\n",
                        anchors::available(&shot.map)
                    ));
                }
            }
        }
        Ok(answer)
    }

    async fn take_plan(
        &self,
        p: &plan::SpecPlan,
    ) -> Result<(String, std::collections::HashMap<String, plan::ShotData>)> {
        let screens = plan::screens(p);
        let mut stems = Vec::new();
        for s in &screens {
            let stem = file_stem(&s.name)?;
            ensure!(
                !stems.contains(&stem),
                "Screen names \"{}\" and another one give the same file name: rename one.",
                s.name
            );
            stems.push(stem);
        }
        let pages: Vec<PageShot> = screens
            .iter()
            .map(|s| PageShot {
                page: s.page.clone(),
                name: s.name.clone(),
                width: s.width,
                height: s.height,
                hide_chatter: !plan::needs_chatter(p, s),
                prototype: prototype_for(p.prototype.as_ref(), s.model.as_deref()),
                scenario: s.scenario.as_ref().map(|sc| browser::ShotScenario {
                    model: s.model.clone().unwrap_or_default(),
                    setup: (!sc.steps.is_empty()).then(|| {
                        scenario::script(s.model.as_deref().unwrap_or_default(), &s.page, sc)
                    }),
                    click: sc.click.clone(),
                    popup: sc
                        .open_form
                        .as_deref()
                        .map(scenario::open_form_script)
                        .or_else(|| sc.popup.as_ref().map(scenario::popup_script)),
                }),
            })
            .collect();
        let mut shots = std::collections::HashMap::new();
        let mut database = String::new();
        if !pages.is_empty() {
            let prepare = p
                .prototype
                .as_ref()
                .filter(|proto| !proto.is_empty())
                .map(|proto| browser::Prepare {
                    setup: proto::setup_js(proto),
                    undo: proto::undo_js,
                });
            let (header, taken) = self
                .shoot(&p.version, &p.modules, &pages, prepare.as_ref())
                .await?;
            database = header
                .split(". Place")
                .next()
                .unwrap_or_default()
                .to_string();
            for ((stem, shot, map), screen) in taken.into_iter().zip(&screens) {
                let png = fs::read(&shot.out).context("The screenshot was not saved.")?;
                shots.insert(
                    screen.name.clone(),
                    plan::ShotData {
                        path: format!("screenshots/{stem}.png"),
                        png,
                        map,
                    },
                );
            }
        }
        Ok((database, shots))
    }

    /// Where `anchor` is on the screenshot shown by `image`, from the map saved with it.
    fn anchor_area(&self, scene: &Scene, image: &str, anchor: &str) -> Result<anchors::Area> {
        let source = scene.source_of(image).with_context(|| {
            format!("Element {image} is not a screenshot placed with diagram_add_image.")
        })?;
        let map_path = self
            .session_file(&source.replace(".png", ".json"))
            .with_context(|| {
                format!("There is no map of what is on {source}: take it with odoo_screenshots.")
            })?;
        let map: Vec<Element> = serde_json::from_str(&fs::read_to_string(map_path)?)
            .context("The screenshot's map is unreadable.")?;
        anchors::locate(&map, anchor)
    }

    fn scene_path(&self) -> PathBuf {
        self.session_dir.join(SCENE_FILE)
    }

    fn load(&self) -> Result<Scene> {
        let raw =
            fs::read_to_string(self.scene_path()).context("The session has no diagram file.")?;
        Scene::parse(&raw)
    }

    /// Load, change and save the diagram as one step; nothing is written when the change fails.
    async fn edit(&self, change: impl FnOnce(&mut Scene) -> Result<String>) -> CallToolResult {
        let _guard = self.lock.lock().await;
        reply(self.load().and_then(|mut scene| {
            let message = change(&mut scene)?;
            write_atomic(&self.scene_path(), scene.to_json().as_bytes())?;
            Ok(message)
        }))
    }

    /// A file inside the session folder; anything else is refused.
    fn session_file(&self, relative: &str) -> Result<PathBuf> {
        let rel = Path::new(relative);
        ensure!(
            rel.is_relative(),
            "Use a path inside the session folder, like screenshots/x.png."
        );
        let root = self
            .session_dir
            .canonicalize()
            .context("The session folder is missing.")?;
        let path = root
            .join(rel)
            .canonicalize()
            .with_context(|| format!("{relative} does not exist."))?;
        ensure!(
            path.starts_with(&root),
            "Only files inside the session folder can be used."
        );
        Ok(path)
    }
}

/// A safe file name: lowercase letters, digits and underscores only.
/// The Odoo version the user chose for the session (in its `session.json`).
fn session_version(session_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(session_dir.join("session.json")).ok()?;
    let meta: serde_json::Value = serde_json::from_str(&text).ok()?;
    meta["version"].as_str().map(String::from)
}

/// The part of the prototype a screen of `model` depends on: what is on that model,
/// and every new model (a screen may link to one).
fn prototype_for(proto: Option<&proto::Prototype>, model: Option<&str>) -> serde_json::Value {
    let Ok(serde_json::Value::Object(mut all)) = serde_json::to_value(proto) else {
        return serde_json::Value::Null;
    };
    for (key, items) in all.iter_mut() {
        if let (false, serde_json::Value::Array(items)) = (key == "models", items) {
            items.retain(|i| i.get("model").and_then(|m| m.as_str()) == model);
        }
    }
    serde_json::Value::Object(all)
}

fn file_stem(name: &str) -> Result<String> {
    let mut stem = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            stem.push(c);
        } else if !stem.is_empty() && !stem.ends_with('_') {
            stem.push('_');
        }
    }
    let stem: String = stem.trim_end_matches('_').chars().take(60).collect();
    ensure!(
        !stem.is_empty(),
        "Give the screenshot a name, like \"sales_order_form\"."
    );
    Ok(stem)
}

/// One line per thing on a screenshot, ready to be used as an anchor.
fn describe(map: &[Element]) -> String {
    if map.is_empty() {
        return "  (nothing recognised: use pixel positions)".into();
    }
    map.iter()
        .take(120)
        .map(|e| {
            let anchor = if e.name.is_empty() {
                format!("{}:\"{}\"", e.kind, e.text)
            } else {
                format!("{}:{}", e.kind, e.name)
            };
            let text = if e.name.is_empty() || e.text.is_empty() {
                String::new()
            } else {
                format!(" \"{}\"", e.text)
            };
            format!("  {anchor}{text} at {},{} {}x{}", e.x, e.y, e.w, e.h)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Tells the assistant right away when what it placed covers other text or boxes,
/// so it fixes the layout itself (e.g. with diagram_move) instead of leaving it.
fn overlap_note(scene: &Scene, id: &str) -> String {
    let others = scene.overlapping(id);
    if others.is_empty() {
        return String::new();
    }
    format!(
        " Warning: it overlaps {}; move one of them so both stay readable.",
        others.join(", ")
    )
}

/// A spot given in a screenshot's own pixels, or on the canvas.
fn target(image: Option<String>, x: f64, y: f64) -> Target {
    match image {
        Some(image) => Target::OnImage { image, x, y },
        None => Target::Point(x, y),
    }
}

fn parse_color(name: &str) -> Result<Color> {
    Color::parse(name).with_context(|| {
        format!(
            "Unknown colour \"{name}\". Use one of: {}.",
            Color::NAMES.join(", ")
        )
    })
}

/// The assistant sometimes writes a backslash followed by "n" where it means a line break.
fn unescape(text: &str) -> String {
    text.replace("\\n", "\n")
}

fn reply(result: Result<String>) -> CallToolResult {
    match result {
        Ok(message) => CallToolResult::success(vec![ContentBlock::text(message)]),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(format!("{e:#}"))]),
    }
}

/// Write via a temp file + rename so the app never reads a half-written diagram.
fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let tmp = path.with_extension("excalidraw.tmp");
    fs::write(&tmp, contents).context("Could not write the diagram.")?;
    fs::rename(&tmp, path).context("Could not save the diagram.")
}

#[tool_handler(
    name = "odoo-dev-specs",
    instructions = "Tools to build the spec diagram of the current session. Elements are referenced by the ids these tools return; call diagram_summary to see what is already there."
)]
impl ServerHandler for DiagramServer {}
