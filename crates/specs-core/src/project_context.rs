//! A project's context, read by every session of the project (like a Claude
//! Desktop project): the person's instructions, files, and the client's own
//! customizations (a Studio export or custom modules).
//!
//! ```text
//! <root>/<Project>/.context/
//!     instructions.md
//!     memory.md      what the assistant learned about the client, across sessions
//!     project.json   settings (the client's test database)
//!     attachments/   files (a PDF as its text, personal data removed)
//!     modules/       uploaded modules (a Studio export, a zip), customer records left out
//!     addons/        copies of the linked folders' modules, customer records left
//!                    out: what the assistant reads and the project's databases install
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::fsutil::write_atomic;
use crate::workspace::Workspace;

const DIR: &str = ".context";
const INSTRUCTIONS: &str = "instructions.md";
const MODULES: &str = "modules";
const MEMORY: &str = "memory.md";
const SETTINGS: &str = "project.json";
const ADDONS: &str = "addons";
/// Files the AI can read as they are (a PDF is turned into text first).
const READABLE: [&str; 11] = [
    "md", "txt", "csv", "json", "xml", "py", "png", "jpg", "jpeg", "gif", "webp",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectContext {
    pub instructions: String,
    /// What the assistant keeps about the client from one session to the next.
    pub memory: String,
    /// The project's local databases (they install its modules).
    pub databases: Vec<String>,
    /// Folders of the client's custom modules (an Odoo.sh repository), linked.
    pub module_folders: Vec<ModuleFolder>,
    pub files: Vec<ContextFile>,
    pub modules: Vec<ContextModule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextFile {
    /// As listed, e.g. "meeting notes.md" or "quotation.md" (from quotation.pdf).
    pub name: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ModuleSource {
    /// Made with Studio (data only).
    Studio,
    /// A custom module (may hold Python).
    Module,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextModule {
    pub name: String,
    pub source: ModuleSource,
    /// Records of business data (contacts, products...) left out when imported.
    #[serde(default)]
    pub removed_records: u32,
    /// Where a custom module was imported from.
    #[serde(default)]
    pub path: Option<String>,
}

/// A linked folder and the modules used from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModuleFolder {
    pub path: String,
    pub modules: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Settings {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    databases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    module_folders: Vec<FolderSetting>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FolderSetting {
    path: String,
    /// Modules of the folder not used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left_out: Vec<String>,
}

/// What the project's databases run with: the folders on the addons path, and the
/// modules to install.
#[derive(Debug, Clone, PartialEq)]
pub struct Addons {
    pub folders: Vec<PathBuf>,
    pub modules: Vec<String>,
}

/// The project's context folder (created on first use).
pub fn dir(ws: &Workspace, project: &str) -> Result<PathBuf> {
    let dir = ws.project_dir(project)?.join(DIR);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn modules_dir(ws: &Workspace, project: &str) -> Result<PathBuf> {
    let dir = dir(ws, project)?.join(MODULES);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn files_dir(ws: &Workspace, project: &str) -> Result<PathBuf> {
    let dir = dir(ws, project)?.join(crate::attachments::FOLDER);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn read(ws: &Workspace, project: &str) -> Result<ProjectContext> {
    let root = dir(ws, project)?;
    let instructions = fs::read_to_string(root.join(INSTRUCTIONS)).unwrap_or_default();
    let mut files: Vec<ContextFile> = fs::read_dir(files_dir(ws, project)?)?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| ContextFile {
            name: e.file_name().to_string_lossy().into_owned(),
            bytes: e.metadata().map(|m| m.len()).unwrap_or(0),
        })
        // A PDF's layout picture goes with its text.
        .filter(|f| !f.name.ends_with("-layout.png"))
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let mut modules: Vec<ContextModule> = fs::read_dir(modules_dir(ws, project)?)?
        .flatten()
        .filter(|e| e.path().join("__manifest__.py").is_file())
        .map(|e| {
            let info = fs::read_to_string(e.path().join(INFO))
                .ok()
                .and_then(|t| serde_json::from_str::<ContextModule>(&t).ok());
            let name = e.file_name().to_string_lossy().into_owned();
            info.map(|i| ContextModule {
                name: name.clone(),
                ..i
            })
            .unwrap_or(ContextModule {
                source: source_of(&e.path()),
                name,
                removed_records: 0,
                path: None,
            })
        })
        .collect();
    modules.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(ProjectContext {
        instructions,
        memory: fs::read_to_string(root.join(MEMORY)).unwrap_or_default(),
        databases: settings(&root).databases,
        module_folders: settings(&root)
            .module_folders
            .iter()
            .map(|f| ModuleFolder {
                path: f.path.clone(),
                modules: folder_modules(f),
            })
            .collect(),
        files,
        modules,
    })
}

fn settings(root: &Path) -> Settings {
    fs::read_to_string(root.join(SETTINGS))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// The file the assistant adds what it learns about the client to.
pub fn memory_file(ws: &Workspace, project: &str) -> Result<PathBuf> {
    Ok(dir(ws, project)?.join(MEMORY))
}

pub fn set_memory(ws: &Workspace, project: &str, text: &str) -> Result<()> {
    write_atomic(&memory_file(ws, project)?, text.trim().as_bytes())
}

fn edit_settings(ws: &Workspace, project: &str, change: impl FnOnce(&mut Settings)) -> Result<()> {
    let root = dir(ws, project)?;
    let mut s = settings(&root);
    change(&mut s);
    write_atomic(
        &root.join(SETTINGS),
        serde_json::to_string_pretty(&s)?.as_bytes(),
    )
}

/// Remove one line the assistant remembered.
pub fn forget_memory(ws: &Workspace, project: &str, line: &str) -> Result<()> {
    let file = memory_file(ws, project)?;
    let text = fs::read_to_string(&file).unwrap_or_default();
    let kept: Vec<&str> = text.lines().filter(|l| l.trim() != line.trim()).collect();
    write_atomic(&file, kept.join("\n").trim().as_bytes())
}

pub fn link_database(ws: &Workspace, project: &str, database: &str) -> Result<()> {
    ensure!(!database.trim().is_empty(), "Choose a database.");
    edit_settings(ws, project, |s| {
        if !s.databases.iter().any(|d| d == database) {
            s.databases.push(database.into());
        }
    })
}

/// The database stays; the project no longer uses it.
pub fn unlink_database(ws: &Workspace, project: &str, database: &str) -> Result<()> {
    edit_settings(ws, project, |s| s.databases.retain(|d| d != database))
}

/// The modules found in a linked folder, less those left out.
fn folder_modules(f: &FolderSetting) -> Vec<String> {
    find_modules(Path::new(&f.path), 3)
        .iter()
        .filter_map(|m| m.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !f.left_out.contains(n))
        .collect()
}

/// Link a folder of the client's modules (one module or a repository of them): it
/// is read where it is, so the project follows the repository.
pub fn add_module_folder(ws: &Workspace, project: &str, path: &Path) -> Result<ModuleFolder> {
    ensure!(path.is_dir(), "Choose the folder of the client's modules.");
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let setting = FolderSetting {
        path: path.display().to_string(),
        left_out: vec![],
    };
    let modules = folder_modules(&setting);
    ensure!(
        !modules.is_empty(),
        "No Odoo module there: a module is a folder with a __manifest__.py."
    );
    edit_settings(ws, project, |s| {
        s.module_folders.retain(|f| f.path != setting.path);
        s.module_folders.push(setting.clone());
    })?;
    Ok(ModuleFolder {
        path: setting.path,
        modules,
    })
}

pub fn remove_module_folder(ws: &Workspace, project: &str, path: &str) -> Result<()> {
    edit_settings(ws, project, |s| s.module_folders.retain(|f| f.path != path))
}

/// Stop using one module of a linked folder (it stays on the disk).
pub fn leave_out_module(ws: &Workspace, project: &str, path: &str, module: &str) -> Result<()> {
    edit_settings(ws, project, |s| {
        if let Some(f) = s.module_folders.iter_mut().find(|f| f.path == path) {
            if !f.left_out.iter().any(|m| m == module) {
                f.left_out.push(module.into());
            }
        }
    })
}

/// Bring the copies of the linked folders' modules up to date (customer records
/// left out), and say what the project's databases run with.
pub fn addons(ws: &Workspace, project: &str) -> Result<Addons> {
    let root = dir(ws, project)?;
    let linked = root.join(ADDONS);
    let mut modules = Vec::new();
    for f in settings(&root).module_folders {
        for module in find_modules(Path::new(&f.path), 3) {
            let Some(name) = module.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if f.left_out.contains(&name) || modules.contains(&name) {
                continue;
            }
            sync_module(&module, &linked.join(&name))?;
            modules.push(name);
        }
    }
    // Modules no longer linked go.
    if let Ok(entries) = fs::read_dir(&linked) {
        for e in entries.flatten() {
            if !modules.contains(&e.file_name().to_string_lossy().into_owned()) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
    let mut folders = vec![];
    if !modules.is_empty() {
        folders.push(linked);
    }
    let uploaded = read(ws, project)?.modules;
    if !uploaded.is_empty() {
        folders.push(modules_dir(ws, project)?);
        modules.extend(uploaded.into_iter().map(|m| m.name));
    }
    Ok(Addons { folders, modules })
}

/// Copy a module again only when one of its files changed since the last copy.
fn sync_module(from: &Path, to: &Path) -> Result<()> {
    fn newest(dir: &Path) -> u128 {
        fs::read_dir(dir)
            .map(|r| {
                r.flatten()
                    .map(|e| {
                        let p = e.path();
                        if p.is_dir() {
                            newest(&p)
                        } else {
                            e.metadata()
                                .and_then(|m| m.modified())
                                .ok()
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map_or(0, |d| d.as_nanos())
                        }
                    })
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0)
    }
    const STAMP: &str = ".synced";
    let stamp = newest(from).to_string();
    if fs::read_to_string(to.join(STAMP)).is_ok_and(|s| s == stamp) {
        return Ok(());
    }
    let _ = fs::remove_dir_all(to);
    copy_module(from, to)?;
    fs::write(to.join(STAMP), stamp)?;
    Ok(())
}

/// Put the project's modules on each of its databases' addons path and install
/// those a database lacks.
pub fn install(
    ws: &Workspace,
    project: &str,
    runtime: &odoo_runtime::runtime::Runtime,
) -> Result<()> {
    let addons = addons(ws, project)?;
    let mut errors = vec![];
    for db in read(ws, project)?.databases {
        let done = runtime
            .set_extra_addons(&db, &addons.folders)
            .and_then(|_| runtime.install_missing(&db, &addons.modules));
        if let Err(e) = done {
            errors.push(format!("{db}: {e:#}"));
        }
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

pub fn set_instructions(ws: &Workspace, project: &str, text: &str) -> Result<()> {
    write_atomic(
        &dir(ws, project)?.join(INSTRUCTIONS),
        text.trim().as_bytes(),
    )
}

/// Add a file the AI can read: a PDF becomes its text (personal data removed),
/// others are copied as they are.
pub fn add_file(ws: &Workspace, project: &str, path: &Path) -> Result<ContextFile> {
    let name = path
        .file_name()
        .context("That is not a file.")?
        .to_string_lossy()
        .into_owned();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let folder = files_dir(ws, project)?;
    if ext == "pdf" {
        let a = crate::attachments::attach_pdf(&dir(ws, project)?, path, &Default::default())?;
        let name = Path::new(&a.text_file)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let bytes = fs::metadata(folder.join(&name))
            .map(|m| m.len())
            .unwrap_or(0);
        return Ok(ContextFile { name, bytes });
    }
    if matches!(ext.as_str(), "xlsx" | "xls" | "xlsm" | "ods") {
        let stem = Path::new(&name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .replace(['/', '\\'], "_");
        let target = folder.join(format!("{stem}.md"));
        write_atomic(&target, spreadsheet_text(path, &name)?.as_bytes())?;
        return Ok(ContextFile {
            name: format!("{stem}.md"),
            bytes: fs::metadata(&target)?.len(),
        });
    }
    ensure!(
        READABLE.contains(&ext.as_str()),
        "The assistant cannot read .{ext} files. Add a PDF, a picture or a text file (md, txt, csv...)."
    );
    let target = folder.join(&name);
    fs::copy(path, &target).with_context(|| format!("copying {}", path.display()))?;
    Ok(ContextFile {
        name,
        bytes: fs::metadata(&target)?.len(),
    })
}

pub fn remove_file(ws: &Workspace, project: &str, name: &str) -> Result<()> {
    let name = plain_name(name)?;
    let folder = files_dir(ws, project)?;
    fs::remove_file(folder.join(name)).context("That file is not in the project.")?;
    if let Some(stem) = name.strip_suffix(".md") {
        let _ = fs::remove_file(folder.join(format!("{stem}-layout.png")));
    }
    Ok(())
}

/// Where a module's import details are kept, inside its folder.
const INFO: &str = ".import.json";

/// Import the client's Studio export (a .zip, or its folder). It replaces the
/// previous export: Studio exports all customizations at once.
pub fn import_studio(ws: &Workspace, project: &str, path: &Path) -> Result<Vec<ContextModule>> {
    let old: Vec<String> = read(ws, project)?
        .modules
        .into_iter()
        .filter(|m| m.source == ModuleSource::Studio)
        .map(|m| m.name)
        .collect();
    let imported = import(ws, project, path, ModuleSource::Studio)?;
    for name in old {
        if !imported.iter().any(|m| m.name == name) {
            remove_module(ws, project, &name)?;
        }
    }
    Ok(imported)
}

/// Add the client's custom modules from a folder (one module, or a repository of
/// them); each remembers where it came from.
pub fn import_modules(ws: &Workspace, project: &str, path: &Path) -> Result<Vec<ContextModule>> {
    ensure!(path.is_dir(), "Choose the folder of the client's modules.");
    import(ws, project, path, ModuleSource::Module)
}

/// Records of business data (contacts, products, orders...) are left out: only
/// how Odoo is customized stays.
fn import(
    ws: &Workspace,
    project: &str,
    path: &Path,
    kind: ModuleSource,
) -> Result<Vec<ContextModule>> {
    let unpacked;
    let source = if path.is_file() {
        ensure!(
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip")),
            "Choose a Studio export (.zip) or a folder of modules."
        );
        unpacked = tempdir()?;
        let ok = Command::new("unzip")
            .args([
                "-qo".as_ref(),
                path.as_os_str(),
                "-d".as_ref(),
                unpacked.as_os_str(),
            ])
            .status()
            .context("Could not open the zip (is unzip installed?).")?
            .success();
        ensure!(ok, "Could not open the zip.");
        unpacked.clone()
    } else {
        path.to_path_buf()
    };
    let found = find_modules(&source, 3);
    if found.is_empty() {
        if path.is_file() {
            let _ = fs::remove_dir_all(&source);
        }
        bail!("No Odoo module there: a module is a folder with a __manifest__.py.");
    }
    let target_root = modules_dir(ws, project)?;
    let mut imported = Vec::new();
    for module in found {
        let name = module
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let target = target_root.join(&name);
        let _ = fs::remove_dir_all(&target);
        let removed = copy_module(&module, &target)?;
        let info = ContextModule {
            name,
            source: kind,
            removed_records: removed,
            path: (kind == ModuleSource::Module).then(|| module.display().to_string()),
        };
        write_atomic(&target.join(INFO), serde_json::to_string(&info)?.as_bytes())?;
        imported.push(info);
    }
    if path.is_file() {
        let _ = fs::remove_dir_all(&source);
    }
    imported.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(imported)
}

pub fn remove_module(ws: &Workspace, project: &str, name: &str) -> Result<()> {
    let name = plain_name(name)?;
    let dir = modules_dir(ws, project)?.join(name);
    ensure!(dir.is_dir(), "That module is not in the project.");
    fs::remove_dir_all(dir).context("removing the module")
}

/// What the AI is told with each message of the project's sessions, or `None`
/// when the project has no context.
pub fn prompt(ws: &Workspace, project: &str) -> Option<String> {
    if project.trim().is_empty() {
        return None;
    }
    let ctx = read(ws, project).ok()?;
    let root = dir(ws, project).ok()?;
    let mut out = format!(
        "[Project context, for every session of this client (folder {}):",
        root.display()
    );
    if !ctx.instructions.is_empty() {
        out.push_str(&format!("\nInstructions: {}", ctx.instructions));
    }
    if !ctx.files.is_empty() {
        let names: Vec<&str> = ctx.files.iter().map(|f| f.name.as_str()).collect();
        out.push_str(&format!(
            "\nFiles in {}/: {} (read one when the question needs it).",
            crate::attachments::FOLDER,
            names.join(", ")
        ));
    }
    if !ctx.modules.is_empty() {
        let names: Vec<String> = ctx
            .modules
            .iter()
            .map(|m| match m.source {
                ModuleSource::Studio => format!("{} (Studio)", m.name),
                ModuleSource::Module => m.name.clone(),
            })
            .collect();
        out.push_str(&format!(
            "\nThe client's customizations, in {MODULES}/: {}. They are part of the client's Odoo: \
check them (fields, views, automations, overrides) before saying what exists or proposing a change, \
and say when a request touches one.",
            names.join(", ")
        ));
    }
    if !ctx.module_folders.is_empty() {
        let names: Vec<String> = ctx
            .module_folders
            .iter()
            .flat_map(|f| f.modules.clone())
            .collect();
        out.push_str(&format!(
            "\nThe client's custom modules, in {ADDONS}/: {}. Read them there before saying \
what exists or proposing a change.",
            names.join(", ")
        ));
    }
    let memory = root.join(MEMORY);
    if ctx.memory.is_empty() {
        out.push_str(&format!("\nProject memory: {} (empty).", memory.display()));
    } else {
        out.push_str(&format!(
            "\nProject memory ({}):\n{}",
            memory.display(),
            ctx.memory
        ));
    }
    out.push_str(
        "\nWhen you learn a lasting fact about this client (their setup, a decision, their words \
for things), add it to the project memory as one short line; never customer records or personal data.",
    );
    out.push(']');
    Some(out)
}

fn plain_name(name: &str) -> Result<&str> {
    ensure!(
        !name.is_empty() && !name.contains(['/', '\\']) && name != ".." && name != ".",
        "Invalid name."
    );
    Ok(name)
}

fn tempdir() -> Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("odoo-specs-import-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Module folders under `dir` (a folder with a __manifest__.py), not looking
/// inside a module or into hidden folders.
fn find_modules(dir: &Path, depth: u32) -> Vec<PathBuf> {
    if dir.join("__manifest__.py").is_file() {
        return vec![dir.to_path_buf()];
    }
    if depth == 0 {
        return vec![];
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    entries.sort();
    entries
        .into_iter()
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .flat_map(|p| find_modules(&p, depth - 1))
        .collect()
}

/// A module without Python code is data only, as Studio makes them.
fn source_of(module: &Path) -> ModuleSource {
    fn has_python(dir: &Path) -> bool {
        fs::read_dir(dir).is_ok_and(|r| {
            r.flatten().any(|e| {
                let p = e.path();
                if p.is_dir() {
                    has_python(&p)
                } else {
                    p.extension().is_some_and(|x| x == "py")
                        && p.file_name()
                            .is_some_and(|n| n != "__manifest__.py" && n != "__init__.py")
                }
            })
        })
    }
    if has_python(module) {
        ModuleSource::Module
    } else {
        ModuleSource::Studio
    }
}

/// Models whose records say how Odoo is customized, not who the client works with.
fn is_customization(model: &str) -> bool {
    model.starts_with("ir.")
        || model.starts_with("base.automation")
        || model.starts_with("mail.template")
        || model.starts_with("mail.activity.type")
        || model.starts_with("report.paperformat")
        || model.starts_with("res.groups")
        || model.starts_with("studio.")
        || model.starts_with("web_studio.")
        || model.starts_with("website.page")
        || model.starts_with("product.attribute")
        || model.starts_with("uom.")
}

/// Copy a module, leaving out records of business data; returns how many were left out.
fn copy_module(from: &Path, to: &Path) -> Result<u32> {
    fs::create_dir_all(to)?;
    let mut removed = 0;
    for entry in fs::read_dir(from)?.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let target = to.join(&name);
        let lower = name.to_string_lossy().to_lowercase();
        if path.is_dir() {
            if lower.starts_with('.') || lower == "__pycache__" {
                continue;
            }
            removed += copy_module(&path, &target)?;
        } else if lower.ends_with(".xml") {
            let text = fs::read_to_string(&path).unwrap_or_default();
            let (clean, n) = without_business_records(&text);
            removed += n;
            fs::write(&target, clean)?;
        } else if lower.ends_with(".csv") {
            // A CSV file loads the records of the model it is named after.
            let model = lower.trim_end_matches(".csv").replace('_', ".");
            if is_customization(&model) {
                fs::copy(&path, &target)?;
            } else {
                removed += fs::read_to_string(&path)
                    .map(|t| t.lines().count().saturating_sub(1) as u32)
                    .unwrap_or(0);
            }
        } else if !lower.ends_with(".pyc") {
            fs::copy(&path, &target)?;
        }
    }
    Ok(removed)
}

fn without_business_records(xml: &str) -> (String, u32) {
    static RECORD: OnceLock<Regex> = OnceLock::new();
    let re = RECORD.get_or_init(|| {
        Regex::new(
            r#"(?s)[ \t]*<record\b[^>]*\bmodel="([^"]+)"[^>]*?(?:/>|>.*?</record>)[ \t]*\n?"#,
        )
        .unwrap()
    });
    let mut removed = 0;
    let clean = re.replace_all(xml, |c: &regex::Captures| {
        if is_customization(&c[1]) {
            c[0].to_string()
        } else {
            removed += 1;
            String::new()
        }
    });
    (clean.into_owned(), removed)
}

/// Everything a project holds, for its page: each session's drawing and every file.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectOverview {
    pub drawings: Vec<Drawing>,
    pub files: Vec<ProjectFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Drawing {
    pub session_id: String,
    pub title: String,
    /// Unix time in milliseconds.
    #[ts(type = "number")]
    pub updated_at: u64,
    pub elements: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectFile {
    /// The file as kept, e.g. "quotation.md".
    pub name: String,
    /// As the person knows it, e.g. "quotation.pdf".
    pub shown: String,
    /// The session it was attached in; `None` for the project's own files.
    pub session_id: Option<String>,
    pub session_title: Option<String>,
    #[ts(type = "number")]
    pub bytes: u64,
}

/// A file's content for the viewer: text, or a picture as a data URL.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileContent {
    pub text: Option<String>,
    pub image: Option<String>,
}

pub fn overview(ws: &Workspace, project: &str) -> Result<ProjectOverview> {
    let sessions = ws
        .list()?
        .into_iter()
        .find(|p| p.name == project)
        .map(|p| p.sessions)
        .unwrap_or_default();
    let mut drawings = Vec::new();
    let mut files: Vec<ProjectFile> = read(ws, project)?
        .files
        .into_iter()
        .map(|f| ProjectFile {
            shown: shown_name(
                &files_dir(ws, project).unwrap_or_default().join(&f.name),
                &f.name,
            ),
            name: f.name,
            session_id: None,
            session_title: None,
            bytes: f.bytes,
        })
        .collect();
    for s in &sessions {
        let Ok(dir) = ws.session_dir(project, &s.id) else {
            continue;
        };
        let elements = ws
            .read_scene(project, &s.id)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["elements"].as_array().cloned())
            .map(|els| {
                els.iter()
                    .filter(|e| e["isDeleted"].as_bool() != Some(true))
                    .count() as u32
            })
            .unwrap_or(0);
        if elements > 0 {
            drawings.push(Drawing {
                session_id: s.id.clone(),
                title: s.title.clone(),
                updated_at: s.updated_at,
                elements,
            });
        }
        let Ok(entries) = fs::read_dir(dir.join(crate::attachments::FOLDER)) else {
            continue;
        };
        let mut own: Vec<ProjectFile> = entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter(|e| !e.file_name().to_string_lossy().ends_with("-layout.png"))
            .map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                ProjectFile {
                    shown: shown_name(&e.path(), &name),
                    name,
                    session_id: Some(s.id.clone()),
                    session_title: Some(s.title.clone()),
                    bytes: e.metadata().map(|m| m.len()).unwrap_or(0),
                }
            })
            .collect();
        own.sort_by(|a, b| a.name.cmp(&b.name));
        files.extend(own);
    }
    Ok(ProjectOverview { drawings, files })
}

/// A spreadsheet as text: each sheet as comma-separated lines, personal data removed.
fn spreadsheet_text(path: &Path, name: &str) -> Result<String> {
    use calamine::{open_workbook_auto, Data, Reader};
    let mut book = open_workbook_auto(path).context("Could not read the spreadsheet.")?;
    let mut md = format!(
        "# {name}\n\nA spreadsheet the person added, each sheet as comma-separated lines. \
Personal data the app recognised is replaced by [email], [phone], [amount], [tax id], \
[bank account] or [number].\n"
    );
    for sheet in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&sheet) else {
            continue;
        };
        let lines: Vec<String> = range
            .rows()
            .map(|row| {
                row.iter()
                    .map(|c| match c {
                        Data::Empty => String::new(),
                        other => other.to_string().replace(',', " "),
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect();
        let (clean, _) = crate::attachments::redact(&lines.join("\n"));
        md.push_str(&format!(
            "\n## Sheet {sheet}\n\n```csv\n{}\n```\n",
            clean.trim_end()
        ));
    }
    Ok(md)
}

/// A PDF or spreadsheet kept as text starts with "# <its name>".
fn shown_name(path: &Path, name: &str) -> String {
    if name.ends_with(".md") {
        if let Some(first) = fs::read_to_string(path)
            .ok()
            .and_then(|t| t.lines().next().map(str::to_string))
        {
            if let Some(original) = first.strip_prefix("# ") {
                let lower = original.to_lowercase();
                if [".pdf", ".xlsx", ".xls", ".xlsm", ".ods"]
                    .iter()
                    .any(|e| lower.ends_with(e))
                {
                    return original.to_string();
                }
            }
        }
    }
    name.to_string()
}

/// Open a project file, or a session's when `session` is given.
pub fn open_file(
    ws: &Workspace,
    project: &str,
    session: Option<&str>,
    name: &str,
) -> Result<FileContent> {
    let name = plain_name(name)?;
    let folder = match session {
        Some(id) => ws
            .session_dir(project, id)?
            .join(crate::attachments::FOLDER),
        None => files_dir(ws, project)?,
    };
    let path = folder.join(name);
    ensure!(path.is_file(), "That file is not there any more.");
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    };
    Ok(match mime {
        Some(mime) => {
            use base64::Engine;
            let data = base64::engine::general_purpose::STANDARD.encode(fs::read(&path)?);
            FileContent {
                text: None,
                image: Some(format!("data:{mime};base64,{data}")),
            }
        }
        None => FileContent {
            text: Some(fs::read_to_string(&path).context("This file is not text.")?),
            image: None,
        },
    })
}
