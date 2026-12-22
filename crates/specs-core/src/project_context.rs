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

use anyhow::{ensure, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::fsutil::write_atomic;
use crate::workspace::Workspace;

mod overview;
pub use overview::{open_file, overview, Drawing, FileContent, ProjectFile, ProjectOverview};

const DIR: &str = ".context";
const INSTRUCTIONS: &str = "instructions.md";
const MODULES: &str = "modules";
const MEMORY: &str = "memory.md";
const SETTINGS: &str = "project.json";
const ADDONS: &str = "addons";
/// In a module's copy: the fingerprint of the module it was copied from.
const SYNCED: &str = ".synced";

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
    /// The database new chats use; the first one when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_database: Option<String>,
    /// Databases that do not get the client modules. Listing the exceptions
    /// keeps older projects, where every database got everything, as they were.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    without_client_modules: Vec<String>,
    /// Databases that do not get the Studio customizations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    without_studio: Vec<String>,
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

/// What the client gave the project, installed per database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Customization {
    /// Custom modules, linked from folders or uploaded.
    ClientModules,
    /// The Studio export.
    Studio,
}

/// One of the project's databases and what it gets installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedDatabase {
    pub name: String,
    pub is_default: bool,
    pub client_modules: bool,
    pub studio: bool,
}

/// What a database runs with: the folders on the addons path, and the modules to
/// install.
#[derive(Debug, Clone, PartialEq)]
pub struct Addons {
    pub folders: Vec<PathBuf>,
    pub modules: Vec<String>,
}

/// The project's context folder; it may not exist yet (see [`create_dir`]).
pub fn dir(ws: &Workspace, project: &str) -> Result<PathBuf> {
    Ok(ws.project_dir(project)?.join(DIR))
}

/// Create the project's context folder, so the assistant can be given it and
/// write its memory there.
pub fn create_dir(ws: &Workspace, project: &str) -> Result<PathBuf> {
    let dir = dir(ws, project)?;
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

pub fn modules_dir(ws: &Workspace, project: &str) -> Result<PathBuf> {
    Ok(dir(ws, project)?.join(MODULES))
}

fn files_dir(ws: &Workspace, project: &str) -> Result<PathBuf> {
    Ok(dir(ws, project)?.join(crate::attachments::FOLDER))
}

/// The entries of a folder; none when it does not exist yet.
fn entries(dir: &Path) -> Result<Vec<fs::DirEntry>> {
    match fs::read_dir(dir) {
        Ok(entries) => Ok(entries.flatten().collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e).with_context(|| format!("reading {}", dir.display())),
    }
}

pub fn read(ws: &Workspace, project: &str) -> Result<ProjectContext> {
    let root = dir(ws, project)?;
    let instructions = fs::read_to_string(root.join(INSTRUCTIONS)).unwrap_or_default();
    let mut files: Vec<ContextFile> = entries(&files_dir(ws, project)?)?
        .into_iter()
        .filter(|e| e.path().is_file())
        .map(|e| ContextFile {
            name: e.file_name().to_string_lossy().into_owned(),
            bytes: e.metadata().map(|m| m.len()).unwrap_or(0),
        })
        // A PDF's layout picture goes with its text.
        .filter(|f| !f.name.ends_with(crate::attachments::LAYOUT_SUFFIX))
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let mut modules: Vec<ContextModule> = entries(&modules_dir(ws, project)?)?
        .into_iter()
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
    write_atomic(
        &create_dir(ws, project)?.join(MEMORY),
        text.trim().as_bytes(),
    )
}

fn edit_settings(ws: &Workspace, project: &str, change: impl FnOnce(&mut Settings)) -> Result<()> {
    let root = create_dir(ws, project)?;
    let mut s = settings(&root);
    change(&mut s);
    write_atomic(
        &root.join(SETTINGS),
        serde_json::to_string_pretty(&s)?.as_bytes(),
    )
}

pub fn forget_memory(ws: &Workspace, project: &str, line: &str) -> Result<()> {
    let file = create_dir(ws, project)?.join(MEMORY);
    let text = fs::read_to_string(&file).unwrap_or_default();
    let kept: Vec<&str> = text.lines().filter(|l| l.trim() != line.trim()).collect();
    write_atomic(&file, kept.join("\n").trim().as_bytes())
}

/// The project's databases in order, with the default one and what each gets.
///
/// # Errors
/// The project's context folder cannot be found.
pub fn linked_databases(ws: &Workspace, project: &str) -> Result<Vec<LinkedDatabase>> {
    let s = settings(&dir(ws, project)?);
    let default = s
        .default_database
        .clone()
        .filter(|d| s.databases.contains(d))
        .or_else(|| s.databases.first().cloned());
    Ok(s.databases
        .iter()
        .map(|name| LinkedDatabase {
            name: name.clone(),
            is_default: default.as_ref() == Some(name),
            client_modules: !s.without_client_modules.contains(name),
            studio: !s.without_studio.contains(name),
        })
        .collect())
}

/// Add a database to the project, with every customization.
///
/// # Errors
/// The database belongs to another project (a database belongs to one project).
pub fn link_database(ws: &Workspace, project: &str, database: &str) -> Result<()> {
    ensure!(!database.trim().is_empty(), "Choose a database.");
    if let Some(owner) = owner_of(ws, database)?.filter(|o| o != project) {
        anyhow::bail!("This database belongs to the project {owner}.");
    }
    edit_settings(ws, project, |s| {
        if !s.databases.iter().any(|d| d == database) {
            s.databases.push(database.into());
        }
    })
}

/// The project a database belongs to, if any.
///
/// # Errors
/// The projects cannot be listed.
pub fn owner_of(ws: &Workspace, database: &str) -> Result<Option<String>> {
    for project in ws.list()? {
        if settings(&dir(ws, &project.name)?)
            .databases
            .iter()
            .any(|d| d == database)
        {
            return Ok(Some(project.name));
        }
    }
    Ok(None)
}

/// The database stays; the project no longer uses it.
pub fn unlink_database(ws: &Workspace, project: &str, database: &str) -> Result<()> {
    edit_settings(ws, project, |s| {
        s.databases.retain(|d| d != database);
        s.without_client_modules.retain(|d| d != database);
        s.without_studio.retain(|d| d != database);
        if s.default_database.as_deref() == Some(database) {
            s.default_database = None;
        }
    })
}

/// Make one of the project's databases the one new chats use.
///
/// # Errors
/// The database is not one of the project's.
pub fn set_default_database(ws: &Workspace, project: &str, database: &str) -> Result<()> {
    let linked = linked_databases(ws, project)?;
    ensure!(
        linked.iter().any(|d| d.name == database),
        "This database is not one of the project's."
    );
    edit_settings(ws, project, |s| s.default_database = Some(database.into()))
}

/// Set whether a database of the project gets a customization.
pub fn set_included(
    ws: &Workspace,
    project: &str,
    database: &str,
    customization: Customization,
    included: bool,
) -> Result<()> {
    edit_settings(ws, project, |s| {
        let without = match customization {
            Customization::ClientModules => &mut s.without_client_modules,
            Customization::Studio => &mut s.without_studio,
        };
        without.retain(|d| d != database);
        if !included {
            without.push(database.into());
        }
    })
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

/// The linked folders' modules, in their order, less those left out and repeated.
fn linked_modules(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for f in settings(root).module_folders {
        for module in find_modules(Path::new(&f.path), 3) {
            let Some(name) = module.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !f.left_out.contains(&name) && !found.iter().any(|(n, _)| *n == name) {
                found.push((name, module));
            }
        }
    }
    found
}

/// Bring the copies of the linked folders' modules up to date, customer records
/// left out, and remove copies no longer linked. Returns what could not be done;
/// a module whose copy failed keeps its last copy.
///
/// # Errors
/// The project's context folder cannot be found.
pub fn sync_addons(ws: &Workspace, project: &str) -> Result<Vec<String>> {
    let root = dir(ws, project)?;
    let linked = root.join(ADDONS);
    let modules = linked_modules(&root);
    let mut problems = Vec::new();
    for (name, module) in &modules {
        if let Err(e) = sync_module(module, &linked.join(name)) {
            problems.push(format!("{name} could not be copied again: {e:#}"));
        }
    }
    for e in entries(&linked)? {
        let name = e.file_name().to_string_lossy().into_owned();
        if !modules.iter().any(|(n, _)| *n == name) {
            if let Err(e) = remove_dir(&e.path()) {
                problems.push(format!("{e:#}"));
            }
        }
    }
    Ok(problems)
}

/// What a database of the project runs with: the copies of the linked modules
/// made by [`sync_addons`] and the uploaded custom modules (client modules), and
/// the Studio export, each when the database gets it.
pub fn addons(ws: &Workspace, project: &str, database: &LinkedDatabase) -> Result<Addons> {
    let root = dir(ws, project)?;
    let linked = root.join(ADDONS);
    let mut folders = vec![];
    let mut modules: Vec<String> = Vec::new();
    if database.client_modules {
        modules = linked_modules(&root)
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| linked.join(name).is_dir())
            .collect();
        if !modules.is_empty() {
            folders.push(linked);
        }
    }
    let uploaded: Vec<String> = read(ws, project)?
        .modules
        .into_iter()
        .filter(|m| match m.source {
            ModuleSource::Module => database.client_modules,
            ModuleSource::Studio => database.studio,
        })
        .map(|m| m.name)
        .collect();
    if !uploaded.is_empty() {
        folders.push(modules_dir(ws, project)?);
        modules.extend(uploaded);
    }
    Ok(Addons { folders, modules })
}

/// A module the client gave the project, as databases install it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectModule {
    pub name: String,
    pub customization: Customization,
    /// The folder Odoo installs it from (a copy without customer records).
    pub dir: PathBuf,
    /// Changes whenever one of its files is added, removed or changed.
    pub stamp: String,
}

/// Every module the client gave the project: the copies of the linked modules
/// (made by [`sync_addons`]; a module not copied yet has an empty stamp) and the
/// uploaded ones.
///
/// # Errors
/// The project's context folder cannot be found.
pub fn project_modules(ws: &Workspace, project: &str) -> Result<Vec<ProjectModule>> {
    let root = dir(ws, project)?;
    let copies = root.join(ADDONS);
    let mut modules: Vec<ProjectModule> = linked_modules(&root)
        .into_iter()
        .map(|(name, _)| {
            let dir = copies.join(&name);
            let stamp = fs::read_to_string(dir.join(SYNCED)).unwrap_or_default();
            ProjectModule {
                name,
                customization: Customization::ClientModules,
                dir,
                stamp,
            }
        })
        .collect();
    let uploaded = modules_dir(ws, project)?;
    for m in read(ws, project)?.modules {
        let dir = uploaded.join(&m.name);
        modules.push(ProjectModule {
            stamp: fingerprint(&dir)?,
            customization: match m.source {
                ModuleSource::Module => Customization::ClientModules,
                ModuleSource::Studio => Customization::Studio,
            },
            name: m.name,
            dir,
        });
    }
    Ok(modules)
}

/// The folders of the project's client modules, linked and uploaded.
///
/// # Errors
/// The project's context folder cannot be found.
pub fn client_module_dirs(ws: &Workspace, project: &str) -> Result<Vec<PathBuf>> {
    let mut dirs: Vec<PathBuf> = linked_modules(&dir(ws, project)?)
        .into_iter()
        .map(|(_, path)| path)
        .collect();
    let uploaded = modules_dir(ws, project)?;
    dirs.extend(
        read(ws, project)?
            .modules
            .into_iter()
            .filter(|m| m.source == ModuleSource::Module)
            .map(|m| uploaded.join(m.name)),
    );
    Ok(dirs)
}

/// Copy a module again only when one of its files was added, removed or changed
/// since the last copy. The old copy stays until the new one is complete.
fn sync_module(from: &Path, to: &Path) -> Result<()> {
    const STAMP: &str = SYNCED;
    let stamp = fingerprint(from)?;
    if fs::read_to_string(to.join(STAMP)).is_ok_and(|s| s == stamp) {
        return Ok(());
    }
    let staged = stage_dir(to)?;
    copy_module(from, staged.path())?;
    fs::write(staged.path().join(STAMP), stamp)?;
    replace_dir(staged, to)
}

/// A hash of every file's path, size and modification time under `dir`.
fn fingerprint(dir: &Path) -> Result<String> {
    use std::hash::{Hash, Hasher};
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, u64, u128)>) -> Result<()> {
        for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            let path = entry.path();
            let meta = entry.metadata()?;
            if meta.is_dir() {
                walk(&path, base, out)?;
            } else {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                let relative = path.strip_prefix(base).unwrap_or(&path).to_path_buf();
                out.push((relative, meta.len(), modified));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    files.sort();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    files.hash(&mut hasher);
    Ok(format!("{:016x}", hasher.finish()))
}

/// An empty hidden folder next to `target`, deleted unless [`replace_dir`] moves it
/// in place: on the same disk, so the move is a rename.
fn stage_dir(target: &Path) -> Result<tempfile::TempDir> {
    let parent = target.parent().context("no parent folder")?;
    fs::create_dir_all(parent)?;
    tempfile::Builder::new()
        .prefix(".tmp-")
        .tempdir_in(parent)
        .with_context(|| format!("creating a folder in {}", parent.display()))
}

fn replace_dir(staged: tempfile::TempDir, target: &Path) -> Result<()> {
    remove_dir(target)?;
    let staged = staged.keep();
    fs::rename(&staged, target).with_context(|| format!("replacing {}", target.display()))
}

/// Remove a folder; one already gone is fine.
fn remove_dir(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("deleting {}", dir.display()))
        }
        _ => Ok(()),
    }
}

pub fn set_instructions(ws: &Workspace, project: &str, text: &str) -> Result<()> {
    write_atomic(
        &create_dir(ws, project)?.join(INSTRUCTIONS),
        text.trim().as_bytes(),
    )
}

/// Add any file, as a session attachment is kept: its text without personal
/// data, a picture or code as it is, any other file only named.
pub fn add_file(ws: &Workspace, project: &str, path: &Path) -> Result<ContextFile> {
    let a =
        crate::attachments::attach_document(&create_dir(ws, project)?, path, &Default::default())?;
    let name = Path::new(&a.stored_file)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let bytes = fs::metadata(files_dir(ws, project)?.join(&name))
        .map(|m| m.len())
        .unwrap_or(0);
    Ok(ContextFile { name, bytes })
}

pub fn remove_file(ws: &Workspace, project: &str, name: &str) -> Result<()> {
    let name = plain_name(name)?;
    let folder = files_dir(ws, project)?;
    fs::remove_file(folder.join(name)).context("That file is not in the project.")?;
    if let Some(stem) = name.strip_suffix(".md") {
        let _ = fs::remove_file(folder.join(crate::attachments::layout_of(stem)));
    }
    Ok(())
}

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
    // The unzipped files are the client's: kept inside the project and removed
    // whatever happens.
    let unpacked;
    let source = if path.is_file() {
        ensure!(
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip")),
            "Choose a Studio export (.zip) or a folder of modules."
        );
        unpacked = stage_dir(&create_dir(ws, project)?.join("unzip"))?;
        let ok = Command::new("unzip")
            .args([
                "-qo".as_ref(),
                path.as_os_str(),
                "-d".as_ref(),
                unpacked.path().as_os_str(),
            ])
            .status()
            .context("Could not open the zip (is unzip installed?).")?
            .success();
        ensure!(ok, "Could not open the zip.");
        unpacked.path().to_path_buf()
    } else {
        path.to_path_buf()
    };
    let found = find_modules(&source, 3);
    ensure!(
        !found.is_empty(),
        "No Odoo module there: a module is a folder with a __manifest__.py."
    );
    let target_root = modules_dir(ws, project)?;
    let mut imported = Vec::new();
    for module in found {
        let name = module
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let target = target_root.join(&name);
        let staged = stage_dir(&target)?;
        let removed =
            copy_module(&module, staged.path()).with_context(|| format!("copying {name}"))?;
        let info = ContextModule {
            name,
            source: kind,
            removed_records: removed,
            path: (kind == ModuleSource::Module).then(|| module.display().to_string()),
        };
        write_atomic(
            &staged.path().join(INFO),
            serde_json::to_string(&info)?.as_bytes(),
        )?;
        replace_dir(staged, &target)?;
        imported.push(info);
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
/// for a session without a project.
///
/// # Errors
/// The project's context cannot be read.
pub fn prompt(ws: &Workspace, project: &str) -> Result<Option<String>> {
    if project.trim().is_empty() {
        return Ok(None);
    }
    let ctx = read(ws, project)?;
    let root = dir(ws, project)?;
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
        "\nBefore your final answer, save to the project memory (Edit or Write that file) up to 3 \
short new lines, \"- ...\", about this client that will help the next sessions: a rule from their \
files or the person's message, a decision taken, what already exists in their setup, their words \
for things. Skip what the memory already says; never customer records or personal data.",
    );
    out.push(']');
    Ok(Some(out))
}

fn plain_name(name: &str) -> Result<&str> {
    ensure!(
        !name.is_empty() && !name.contains(['/', '\\']) && name != ".." && name != ".",
        "Invalid name."
    );
    Ok(name)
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
            let text = fs::read_to_string(&path)
                .with_context(|| format!("reading {} as text", path.display()))?;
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
