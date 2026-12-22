//! MCP server giving the assistant tools to edit one session's diagram
//! (`<session>/spec.excalidraw`). Claude Code starts it per chat turn.

pub mod anchors;
pub mod browser;
pub mod graph;
mod options;
pub mod plan;
pub mod proto;
pub mod scenario;
pub mod views;

pub use options::{parse_args, Options};

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, ensure, Context, Result};
use browser::{Element, Shot, Viewport};
use excalidraw::{Color, Placement, Scene, Target};
use odoo_runtime::runtime::{session_database, Runtime};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use specs_core::project_databases::{NoDatabaseYet, NEEDS_DATABASE_FILE};
use specs_core::workspace::Access;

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
pub struct OdooViews {
    /// Models whose screens you will show or point at, e.g. ["purchase.order", "account.move"].
    pub models: Vec<String>,
    /// Odoo version, e.g. "19.0" (the session's when left out).
    pub version: Option<String>,
    /// Modules the models need, e.g. ["purchase"]; missing ones are installed.
    #[serde(default)]
    pub modules: Vec<String>,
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
    /// Set by spec_build: fields the screen's notes point at, whose tab is opened.
    #[serde(skip)]
    #[schemars(skip)]
    pub want: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DiagramServer {
    session_dir: PathBuf,
    /// One edit at a time: each tool reads, changes and writes the whole file.
    lock: Arc<tokio::sync::Mutex<()>>,
    /// Parsed knowledge graphs: each is large and slow to read.
    graphs: Arc<graph::Cache>,
    /// The title of the last plan built and how many times in a row: from its
    /// second build, small issues are listed without asking for another build
    /// (each one re-takes every screenshot). Another plan starts again at one.
    builds: Arc<std::sync::Mutex<(String, usize)>>,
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
            graphs: Arc::default(),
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
        reply(
            self.locked(|this| Ok(serde_json::to_string_pretty(&this.load()?.summary())?))
                .await,
        )
    }

    #[tool(
        description = "Add a box with a label, e.g. a model, a screen part or a step. Returns its id."
    )]
    async fn diagram_add_box(&self, Parameters(p): Parameters<AddBox>) -> CallToolResult {
        self.edit(move |_, scene| {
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
        self.edit(move |this, scene| {
            let color = p.color.as_deref().map(parse_color).transpose()?;
            let area = this.anchor_spot(scene, &p.image_id, &p.anchor)?;
            let on_image = match (&p.image_id, area, p.x, p.y) {
                (Some(image), Some(area), ..) => {
                    let (x, y) = match p.place.as_deref().unwrap_or("below") {
                        "below" => (area.x, area.y + area.h + 8.0),
                        "right" => (area.x + area.w + 12.0, area.y),
                        "above" => (area.x, area.y - 30.0),
                        other => bail!("place must be below, right or above, not \"{other}\"."),
                    };
                    Some((image, x, y))
                }
                (Some(image), None, Some(x), Some(y)) => Some((image, x, y)),
                (Some(_), ..) => bail!("Give an anchor, or x and y, with image_id."),
                (None, ..) => None,
            };
            let at = match on_image {
                Some((image, x, y)) => {
                    let (x, y) = scene.resolve(&target(Some(image.clone()), x, y))?;
                    Placement {
                        x: Some(x),
                        y: Some(y),
                    }
                }
                None => Placement { x: p.x, y: p.y },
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
        self.edit(move |this, scene| {
            let color = p.color.as_deref().map(parse_color).transpose()?;
            let (x, y) = match (this.anchor_spot(scene, &p.image_id, &p.anchor)?, p.x, p.y) {
                // The tip lands on the right edge, half way down: notes sit on the right.
                (Some(a), ..) => (a.x + a.w, a.y + a.h / 2.0),
                (None, Some(x), Some(y)) => (x, y),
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
        self.edit(move |this, scene| {
            let color = p.color.as_deref().map(parse_color).transpose()?;
            let spot = this.anchor_spot(scene, &p.image_id, &p.anchor)?;
            let (x, y, w, h) = match (spot, p.x, p.y, p.width, p.height) {
                // A little room around it, so the outline does not cut the text.
                (Some(a), ..) => (a.x - 4.0, a.y - 4.0, a.w + 8.0, a.h + 8.0),
                (None, Some(x), Some(y), Some(w), Some(h)) => (x, y, w, h),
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
        self.edit(move |_, scene| {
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
        self.edit(move |_, scene| {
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
        self.edit(move |this, scene| {
            let path = this.session_file(&p.path)?;
            let png = fs::read(&path).with_context(|| format!("Could not read {}.", p.path))?;
            let id = scene.add_image(&png, Placement { x: p.x, y: p.y }, p.width)?;
            // So anchors can find what is on it later.
            scene.set_source(&id, &p.path)?;
            Ok(format!("Added image {id}."))
        })
        .await
    }

    #[tool(description = "Change the text of a text, box label, arrow label or frame name.")]
    async fn diagram_set_text(&self, Parameters(p): Parameters<SetText>) -> CallToolResult {
        self.edit(move |_, scene| {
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
        self.edit(move |_, scene| {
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
        description = "What the screens of each model really hold on the local Odoo, read from \
Odoo's own views in seconds: every field, button, tab and list column, by its anchor and label, \
the tab it is in, when it is hidden (a status, a hidden column) and what only a setting or some \
users show. Call it once, with every model of the spec, before writing notes and links: point \
only at what it lists, never at a name from memory."
    )]
    async fn odoo_views(&self, Parameters(p): Parameters<OdooViews>) -> CallToolResult {
        reply(self.read_views(p).await)
    }

    #[tool(
        description = "Everything Odoo has on a model, in one step, from the whole source of the \
session's version (all modules, Community and Enterprise): the fields each module adds, the \
statuses, the buttons of its views, and the methods several modules override. Give `fields` to get \
their full details. Use it instead of searching the source for a model's fields and buttons."
    )]
    async fn odoo_model(&self, Parameters(p): Parameters<OdooModel>) -> CallToolResult {
        reply(
            self.graph(p.version)
                .await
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
            self.graph(p.version)
                .await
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

    #[tool(description = "Delete elements, with their labels and attached arrows.")]
    async fn diagram_delete(&self, Parameters(p): Parameters<DeleteElements>) -> CallToolResult {
        self.edit(move |_, scene| {
            let n = scene.delete(&p.ids)?;
            Ok(format!("Deleted {n} elements."))
        })
        .await
    }
}

impl DiagramServer {
    async fn take_screenshots(&self, p: Screenshots) -> Result<String> {
        let shooting = self.shoot(&p.version, &p.modules, &p.pages, None).await?;
        let mut answer = format!(
            "{}. Place each with diagram_add_image; point at what is on it with `anchor`.\n",
            shooting.source()
        );
        for taken in &shooting.taken {
            answer.push_str(&format!(
                "\nscreenshots/{}.png ({}x{}) of {}:\n{}\n",
                taken.stem,
                taken.shot.viewport.width,
                taken.shot.viewport.height,
                taken.shot.page,
                describe(&taken.capture.map)
            ));
            for problem in &taken.capture.problems {
                answer.push_str(&format!("  Not shown: {problem}\n"));
            }
        }
        Ok(answer)
    }

    async fn read_views(&self, p: OdooViews) -> Result<String> {
        ensure!(!p.models.is_empty(), "Give at least one model.");
        let asked = p
            .version
            .clone()
            .or_else(|| session_version(&self.session_dir))
            .unwrap_or_else(|| "19.0".to_string());
        let (running, version, _) = self.odoo(&asked, &p.modules).await?;
        let models = p.models.clone();
        tokio::task::spawn_blocking(move || {
            let rpc = views::Rpc::login(&running.url(), &running.database)?;
            let parts: Vec<String> = models
                .iter()
                .map(|m| {
                    views::read(&rpc, m, &version)
                        .unwrap_or_else(|e| format!("{m}: could not read its views ({e:#})."))
                })
                .collect();
            anyhow::Ok(parts.join("\n\n"))
        })
        .await
        .context("reading the views")?
    }

    /// The session's Odoo, started if needed: its database (the one the user chose,
    /// else the project's), the version it runs and whether the user chose it. No
    /// database is made here: without one, the app is told to ask the user for a
    /// version. Read only sessions use their database as it is.
    async fn odoo(
        &self,
        version: &str,
        modules: &[String],
    ) -> Result<(odoo_runtime::runtime::Running, String, bool)> {
        let runtime = self
            .runtime
            .clone()
            .context("Odoo screenshots are not available: the local Odoo runtime is not set up.")?;
        // The version the user chose for the session wins over the one the AI asked for.
        let asked = session_version(&self.session_dir).unwrap_or_else(|| version.to_string());
        let modules = modules.to_vec();
        let session_dir = self.session_dir.clone();
        let (running, version, chosen) = tokio::task::spawn_blocking(move || {
            let access = Access::of_session(&session_dir);
            let existing = |name: &String| runtime.databases().is_ok_and(|all| all.contains(name));
            let chosen = match access {
                Access::ReadOnly => session_database(&session_dir).filter(existing),
                Access::AskFirst | Access::Auto => {
                    match project_database(&session_dir, &runtime)? {
                        Some(name) => Some(name),
                        None => session_database(&session_dir).filter(existing),
                    }
                }
            };
            let Some(database) = chosen else {
                if access == Access::ReadOnly {
                    bail!(
                        "This session is read only and has no database to look at. Answer from \
the source (odoo_model, odoo_where_used), or ask the user to allow changes."
                    );
                }
                let _ = fs::write(session_dir.join(NEEDS_DATABASE_FILE), &asked);
                return Err(NoDatabaseYet.into());
            };
            let info = runtime.database_info(&database)?;
            if access == Access::ReadOnly {
                let missing: Vec<&String> = modules
                    .iter()
                    .filter(|m| !info.modules.contains(m))
                    .collect();
                ensure!(
                    missing.is_empty(),
                    "This session is read only: {} not installed and will not be. Use the \
installed apps, or ask the user to allow changes.",
                    missing
                        .iter()
                        .map(|m| m.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            } else {
                runtime.install_missing(&database, &modules)?;
            }
            let version = if info.version.is_empty() {
                asked
            } else {
                info.version
            };
            let _ = runtime.touch_database(&database);
            let running = runtime.ensure_running(&version, &database)?;
            anyhow::Ok((running, version, true))
        })
        .await
        .context("starting Odoo")??;
        Ok((running, version, chosen))
    }

    /// Take the pages on the session's database (started if needed) and save each
    /// PNG with the map of what is on it.
    async fn shoot(
        &self,
        version: &str,
        modules: &[String],
        pages: &[PageShot],
        prepare: Option<&browser::Prepare>,
    ) -> Result<Shooting> {
        ensure!(!pages.is_empty(), "Give at least one page.");
        // A prototype, a record copy put in a state, or a clicked button changes
        // records; a pop-up drawn over the page does not.
        let changes_records = prepare.is_some()
            || pages.iter().any(|p| {
                p.scenario
                    .as_ref()
                    .is_some_and(|s| s.setup.is_some() || s.click.is_some())
            });
        match Access::of_session(&self.session_dir) {
            _ if !changes_records => {}
            Access::Auto => {}
            Access::AskFirst => bail!(
                "This session asks first: screens with a prototype or records in a given state \
change the database. Describe what you would change and ask the user to switch to Auto, \
or take the screens as they are."
            ),
            Access::ReadOnly => bail!(
                "This session is read only: no prototype or records in a given state. Take the \
screens as they are."
            ),
        }
        let mut files: Vec<String> = Vec::new();
        for page in pages {
            let stem = file_stem(&page.name)?;
            ensure!(
                !files.contains(&stem),
                "Screen names \"{}\" and another one give the same file name: rename one.",
                page.name
            );
            files.push(stem);
        }
        let (running, version, chosen) = self.odoo(version, modules).await?;

        tokio::fs::create_dir_all(self.session_dir.join("screenshots")).await?;
        let shots: Vec<Shot> = pages
            .iter()
            .zip(&files)
            .map(|(page, stem)| Shot {
                page: page.page.clone(),
                viewport: Viewport {
                    width: page.width.unwrap_or(1440).clamp(320, 3840),
                    height: page.height.unwrap_or(900).clamp(240, 2160),
                },
                out: self.session_dir.join(format!("screenshots/{stem}.png")),
                scenario: page.scenario.clone(),
                hide_chatter: page.hide_chatter,
                want: page.want.clone(),
            })
            .collect();
        let captures = browser::screenshots_prepared(&running.url(), &shots, prepare).await?;
        let taken: Vec<Taken> = shots
            .into_iter()
            .zip(files)
            .zip(captures)
            .map(|((shot, stem), capture)| Taken {
                stem,
                shot,
                capture,
            })
            .collect();
        let maps: Vec<(PathBuf, String)> = taken
            .iter()
            .map(|t| {
                let path = self
                    .session_dir
                    .join(format!("screenshots/{}.json", t.stem));
                Ok((path, serde_json::to_string(&t.capture.map)?))
            })
            .collect::<Result<_>>()?;
        tokio::task::spawn_blocking(move || {
            maps.iter()
                .try_for_each(|(path, json)| write_atomic(path, json.as_bytes()))
        })
        .await
        .context("saving the screenshots' maps")??;
        Ok(Shooting {
            version,
            database: running.database,
            chosen,
            taken,
        })
    }

    /// The knowledge graph of `version` (the session's when left out), built from its
    /// source the first time and parsed once per server.
    async fn graph(&self, version: Option<String>) -> Result<Arc<serde_json::Value>> {
        let runtime = self
            .runtime
            .clone()
            .context("The Odoo source is not available: the local Odoo runtime is not set up.")?;
        let (session_dir, graphs) = (self.session_dir.clone(), self.graphs.clone());
        tokio::task::spawn_blocking(move || {
            let version = version
                .or_else(|| session_version(&session_dir))
                .context("Which Odoo version? Give `version`, e.g. \"19.0\".")?;
            let path = graph::ensure(
                &runtime.source_dir(&version),
                &runtime.source_dirs_for(&version),
            )?;
            graphs.get(&path)
        })
        .await
        .context("reading the Odoo graph")?
    }

    /// Take every screen of the plan in one go, then lay the whole spec out.
    async fn build_spec(&self, mut p: plan::SpecPlan) -> Result<String> {
        plan::heal(&mut p);
        plan::auto_prototype(&mut p);
        plan::validate(&p)?;
        let (shots, source) = self.shoot_plan(&p).await?;
        let title = p.title.clone();
        let (report, shots) = self
            .locked(move |this| {
                let mut scene = this.load()?;
                let mut report = plan::build(&mut scene, &p, &shots)?;
                for shot in shots.values() {
                    report
                        .warnings
                        .extend(shot.problems.iter().map(ToString::to_string));
                }
                write_atomic(&this.scene_path(), scene.to_json().as_bytes())?;
                Ok((report, shots))
            })
            .await?;
        let builds = {
            let mut last = self.builds.lock().unwrap();
            if last.0 != title {
                *last = (title, 0);
            }
            last.1 += 1;
            last.1
        };
        Ok(build_answer(&report, source.as_deref(), builds, &shots))
    }

    /// Every screen of the plan, taken in one go with its prototype: the shots by
    /// screen name, and where they come from (`None` for a plan without screens).
    async fn shoot_plan(
        &self,
        p: &plan::SpecPlan,
    ) -> Result<(HashMap<String, plan::ShotData>, Option<String>)> {
        let screens = plan::screens(p);
        if screens.is_empty() {
            return Ok((HashMap::new(), None));
        }
        let pages: Vec<PageShot> = screens
            .iter()
            .map(|s| PageShot {
                page: s.page.clone(),
                name: s.name.clone(),
                width: s.width,
                height: s.height,
                hide_chatter: !plan::needs_chatter(p, s),
                want: plan::wanted_fields(s),
                scenario: scenario::for_screen(s),
            })
            .collect();
        let prepare = p
            .prototype
            .as_ref()
            .filter(|proto| !proto.is_empty())
            .map(|proto| browser::Prepare {
                setup: proto::setup_js(proto),
                undo: proto::undo_js,
            });
        let shooting = self
            .shoot(&p.version, &p.modules, &pages, prepare.as_ref())
            .await?;
        let source = shooting.source();
        let mut shots = HashMap::new();
        for (taken, screen) in shooting.taken.into_iter().zip(&screens) {
            let png = tokio::fs::read(&taken.shot.out)
                .await
                .context("The screenshot was not saved.")?;
            shots.insert(
                screen.name.clone(),
                plan::ShotData {
                    path: format!("screenshots/{}.png", taken.stem),
                    png,
                    map: taken.capture.map,
                    problems: taken.capture.problems,
                },
            );
        }
        Ok((shots, Some(source)))
    }

    /// Where a tool's `anchor` is on its `image_id` screenshot; `None` without an anchor.
    fn anchor_spot(
        &self,
        scene: &Scene,
        image: &Option<String>,
        anchor: &Option<String>,
    ) -> Result<Option<excalidraw::Rect>> {
        match (image, anchor) {
            (Some(image), Some(anchor)) => self.anchor_area(scene, image, anchor).map(Some),
            (None, Some(_)) => bail!("Give image_id with anchor."),
            (_, None) => Ok(None),
        }
    }

    /// Where `anchor` is on the screenshot shown by `image`, from the map saved with it.
    fn anchor_area(&self, scene: &Scene, image: &str, anchor: &str) -> Result<excalidraw::Rect> {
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
        anchors::locate(&map, &anchor.into())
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
    async fn edit(
        &self,
        change: impl FnOnce(&Self, &mut Scene) -> Result<String> + Send + 'static,
    ) -> CallToolResult {
        reply(
            self.locked(|this| {
                let mut scene = this.load()?;
                let message = change(this, &mut scene)?;
                write_atomic(&this.scene_path(), scene.to_json().as_bytes())?;
                Ok(message)
            })
            .await,
        )
    }

    /// Run `work` on the diagram file alone (one tool at a time), on the blocking
    /// pool: reading, laying out and writing a diagram is slow file and CPU work.
    async fn locked<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Self) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let guard = self.lock.clone().lock_owned().await;
        let this = self.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            work(&this)
        })
        .await
        .context("The diagram change stopped unexpectedly.")?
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

/// The Odoo version the user chose for the session (in its `session.json`).
fn session_version(session_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(session_dir.join("session.json")).ok()?;
    let meta: serde_json::Value = serde_json::from_str(&text).ok()?;
    meta["version"].as_str().map(String::from)
}

/// A safe file name: lowercase letters, digits and underscores only.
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

/// Screenshots taken on the session's database for one call.
struct Shooting {
    version: String,
    database: String,
    /// The user chose the database (else it was picked for the version).
    chosen: bool,
    taken: Vec<Taken>,
}

impl Shooting {
    /// Where the screenshots come from, for the answer.
    fn source(&self) -> String {
        let whose = if self.chosen {
            "the session's database, chosen by the user"
        } else {
            "a database of that version, picked automatically"
        };
        format!("Odoo {} ({whose}: {})", self.version, self.database)
    }
}

/// One page taken: its file stem in `screenshots/`, how it was asked and what it shows.
struct Taken {
    stem: String,
    shot: Shot,
    capture: browser::Capture,
}

/// The answer to spec_build. From the second build of the same plan, warnings are
/// listed as done (each build re-takes every screenshot); before, they are to fix,
/// with what each screen has to point at.
fn build_answer(
    report: &plan::Report,
    source: Option<&str>,
    builds: usize,
    shots: &HashMap<String, plan::ShotData>,
) -> String {
    let mut answer = format!("Built the spec: {} elements.", report.elements);
    if let Some(source) = source {
        answer.push_str(&format!(" Screens from {source}."));
    }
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
        for (name, shot) in shots {
            answer.push_str(&format!("\n{name}:\n{}\n", describe(&shot.map)));
        }
    }
    answer
}

/// One line per thing on a screenshot, ready to be used as an anchor.
fn describe(map: &[Element]) -> String {
    if map.is_empty() {
        return "  (nothing recognised: use pixel positions)".into();
    }
    map.iter()
        .take(120)
        .map(|e| {
            let anchor = e.anchor();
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

/// Write via a temp file + rename so the app never reads a half-written file.
fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, contents).with_context(|| format!("Could not write {}.", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("Could not save {}.", path.display()))
}

#[tool_handler(
    name = "odoo-dev-specs",
    instructions = "Tools to build the spec diagram of the current session. Elements are referenced by the ids these tools return; call diagram_summary to see what is already there."
)]
impl ServerHandler for DiagramServer {}

/// In a project chat, the project's database for it, made and set up when
/// needed; `None` outside projects. A chat folder sits at
/// `<workspace>/<project folder>/<chat id>`.
fn project_database(session_dir: &std::path::Path, runtime: &Runtime) -> Result<Option<String>> {
    let (Some(chat), Some(root)) = (
        session_dir.file_name().and_then(|n| n.to_str()),
        session_dir.parent().and_then(std::path::Path::parent),
    ) else {
        return Ok(None);
    };
    let ws = specs_core::workspace::Workspace::new(root.to_path_buf());
    if ws.project_of(chat).is_err() {
        return Ok(None);
    }
    let progress_file = session_dir.join(specs_core::project_databases::PROGRESS_FILE);
    let found = specs_core::project_databases::database_for_odoo(&ws, chat, runtime, &mut |p| {
        let _ = std::fs::write(&progress_file, p.to_string());
    });
    let _ = std::fs::remove_file(&progress_file);
    match found {
        Err(e) if e.is::<NoDatabaseYet>() => Ok(None),
        found => found,
    }
}
