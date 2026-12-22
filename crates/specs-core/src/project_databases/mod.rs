//! A project's databases: the local Odoo databases that belong to one project
//! (see `docs/adr/0001-project-owned-databases.md`), what each gets installed,
//! and how a chat of the project gets one ready.

mod record;
mod states;

use std::fs;

use anyhow::{ensure, Result};
use odoo_runtime::runtime::{NewDatabase, Runtime};
use serde::Serialize;

use self::record::InstallRecord;
use self::states::{blocker, odoo_version, Target};
pub use self::states::{CantInstallReason, ModuleState, ModuleStatus};
pub use crate::project_context::Customization;
use crate::project_context::{
    self, client_module_dirs, link_database, linked_databases, project_modules, set_included,
    LinkedDatabase, ProjectModule,
};
use crate::workspace::Workspace;

/// A database the person makes in a project.
#[derive(Debug, Clone, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewProjectDatabase {
    pub label: String,
    pub version: String,
    pub enterprise: bool,
    pub demo_data: bool,
    /// Odoo apps to install with it (technical names).
    pub apps: Vec<String>,
    /// Install the client modules on it.
    pub client_modules: bool,
    /// Install the Studio customizations on it.
    pub studio: bool,
}

/// One of the project's databases, as the project lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectDatabase {
    /// PostgreSQL name.
    pub name: String,
    /// The name people see.
    pub label: String,
    pub version: String,
    pub enterprise: bool,
    /// New chats of the project use it.
    pub is_default: bool,
    /// It gets the client modules.
    pub client_modules: bool,
    /// It gets the Studio customizations.
    pub studio: bool,
    pub running: bool,
    /// Unix time in milliseconds.
    pub last_used: u64,
    /// The project's chats that run on it.
    pub chats: u32,
    /// Each client module and where it stands here.
    pub module_states: Vec<ModuleStatus>,
    /// The Studio customizations, when the project has them and it gets them.
    pub studio_state: Option<ModuleState>,
    #[ts(type = "number")]
    pub size_bytes: u64,
    /// Non-blank lines of code in the customizations it gets.
    #[ts(type = "number")]
    pub custom_lines: u64,
}

/// The Odoo version the client modules' manifests are written for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", content = "versions", rename_all = "camelCase")]
#[ts(export)]
pub enum VersionGuess {
    /// No manifest names a version (or there are no client modules).
    Unknown,
    One(String),
    /// The manifests disagree; the person says which one the client is on.
    Mixed(Vec<String>),
}

/// The file in a chat's folder holding what its Odoo action waits for, while
/// it waits: the AI's tools run in their own process, the app reads it.
pub const PROGRESS_FILE: &str = "odoo-progress.txt";

/// In a session's folder: the AI needed Odoo and there was no database. Holds
/// the version the AI asked for; the app then asks the user to pick one.
pub const NEEDS_DATABASE_FILE: &str = "odoo-needs-database.txt";

/// What the AI's Odoo action waits for, shown as a line in the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preparing {
    CreatingDatabase { version: String, label: String },
    InstallingModules { done: usize, total: usize },
}

impl std::fmt::Display for Preparing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Preparing::CreatingDatabase { version, label } => {
                write!(f, "Creating database {version} named {label}…")
            }
            Preparing::InstallingModules { done, total } => {
                write!(f, "Installing client modules… {done} of {total}")
            }
        }
    }
}

/// The AI needed Odoo, but the session has no database to use yet. Databases
/// are only made once the person picks a version ([`create_session_database`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoDatabaseYet;

impl std::fmt::Display for NoDatabaseYet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "This session has no Odoo database yet. The app now asks the user which Odoo \
version to create it in: stop here, tell the user to pick a version below, and continue \
once they say the database is ready."
        )
    }
}

impl std::error::Error for NoDatabaseYet {}

/// Make the session's database in `version`, after the person picked it: a new
/// database of the session's project (with its customizations) or, outside
/// projects, a standard one. The session's version becomes the database's.
///
/// # Errors
/// The session cannot be read, or the database cannot be made or set up.
pub fn create_session_database(
    ws: &Workspace,
    chat: &str,
    runtime: &Runtime,
    version: &str,
    demo_data: bool,
    progress: &mut dyn FnMut(Preparing),
) -> Result<String> {
    let project = ws.project_of(chat)?;
    let name = if project.trim().is_empty() {
        progress(Preparing::CreatingDatabase {
            version: version.to_string(),
            label: format!("Odoo {version}"),
        });
        runtime.database_for_version(version, &[], demo_data)?
    } else {
        let new = first_database(ws, &project, version, demo_data)?;
        progress(Preparing::CreatingDatabase {
            version: version.to_string(),
            label: new.label.clone(),
        });
        create_reporting(ws, &project, &new, runtime, progress)?
    };
    ws.set_database(chat, Some(&name))?;
    ws.set_version(chat, Some(version))?;
    Ok(name)
}

/// The database the AI's Odoo action uses in a project chat: the chat's own,
/// else the project's default; [`NoDatabaseYet`] when the project has none. Client modules it lacks are
/// installed first; changed ones wait for "Update now". A chat outside
/// projects gets its chosen database when that one has customizations of its
/// own, else `None` (the caller picks one by version).
///
/// # Errors
/// The chat cannot be read, or the database cannot be made or set up.
pub fn database_for_odoo(
    ws: &Workspace,
    chat: &str,
    runtime: &Runtime,
    progress: &mut dyn FnMut(Preparing),
) -> Result<Option<String>> {
    let project = ws.project_of(chat)?;
    if project.trim().is_empty() {
        return loose_chat_database(ws, chat, runtime, progress);
    }
    let database = chat_database(ws, &project, chat, runtime)?;
    install_customizations(
        ws,
        &project,
        &database,
        runtime,
        Updates::MissingOnly,
        progress,
    )?;
    Ok(Some(database.name))
}

fn loose_chat_database(
    ws: &Workspace,
    chat: &str,
    runtime: &Runtime,
    progress: &mut dyn FnMut(Preparing),
) -> Result<Option<String>> {
    let Some(name) = ws.session(chat)?.database else {
        return Ok(None);
    };
    let owner = format!("{}{name}", crate::workspace::DATABASE_OWNER);
    let customized =
        project_context::dir(ws, &owner)?.exists() && !project_modules(ws, &owner)?.is_empty();
    if !customized || !runtime.databases()?.contains(&name) {
        return Ok(None);
    }
    let database = linked(ws, &owner, &name)?;
    install_customizations(
        ws,
        &owner,
        &database,
        runtime,
        Updates::MissingOnly,
        progress,
    )?;
    Ok(Some(name))
}

/// The project's databases that still exist, in order, with where each client
/// module stands on them.
///
/// # Errors
/// The project or the local databases cannot be read.
pub fn list(ws: &Workspace, project: &str, runtime: &Runtime) -> Result<Vec<ProjectDatabase>> {
    let existing = runtime.databases()?;
    let sizes: std::collections::HashMap<String, u64> = runtime
        .list_databases()
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.name, d.size_bytes))
        .collect();
    let modules = project_modules(ws, project)?;
    let chats: Vec<Option<String>> = ws
        .list()?
        .into_iter()
        .filter(|p| p.name == project)
        .flat_map(|p| p.sessions)
        .map(|s| s.database)
        .collect();
    linked_databases(ws, project)?
        .into_iter()
        .filter(|d| existing.contains(&d.name))
        .map(|d| {
            let info = runtime.database_info(&d.name)?;
            let installed = runtime.installed_modules(&d.name).unwrap_or_default();
            let record = InstallRecord::load(ws, project, &d.name)?;
            let available = available_modules(runtime, &info, &modules);
            let target = Target {
                version: &info.version,
                available: &available,
            };
            let wanted = |c: Customization| -> Vec<ProjectModule> {
                modules
                    .iter()
                    .filter(|m| m.customization == c && gets(&d, c))
                    .cloned()
                    .collect()
            };
            let module_states = states::states(
                &wanted(Customization::ClientModules),
                &installed,
                &record,
                &target,
            );
            let studio_state =
                states::states(&wanted(Customization::Studio), &installed, &record, &target)
                    .into_iter()
                    .map(|s| s.state)
                    .reduce(worse);
            let gotten: Vec<&ProjectModule> = modules
                .iter()
                .filter(|m| gets(&d, m.customization))
                .collect();
            Ok(ProjectDatabase {
                size_bytes: sizes.get(&d.name).copied().unwrap_or(0),
                custom_lines: gotten.iter().map(|m| lines_of_code(&m.dir)).sum(),
                chats: chats.iter().filter(|c| c.as_ref() == Some(&d.name)).count() as u32,
                name: d.name,
                label: info.label,
                version: info.version,
                enterprise: info.enterprise,
                is_default: d.is_default,
                client_modules: d.client_modules,
                studio: d.studio,
                running: info.running,
                last_used: info.last_used,
                module_states,
                studio_state,
            })
        })
        .collect()
}

/// One of the project's databases, as [`list`] gives it.
///
/// # Errors
/// The database is not one of the project's, or cannot be read.
pub fn details(
    ws: &Workspace,
    project: &str,
    database: &str,
    runtime: &Runtime,
) -> Result<ProjectDatabase> {
    list(ws, project, runtime)?
        .into_iter()
        .find(|d| d.name == database)
        .ok_or_else(|| anyhow::anyhow!("{database} is not one of the project's databases."))
}

/// Make a database in the project and install what it should get.
///
/// # Errors
/// The database cannot be made, or its customizations cannot be installed (it is
/// kept and stays in the project).
pub fn create(
    ws: &Workspace,
    project: &str,
    new: &NewProjectDatabase,
    runtime: &Runtime,
) -> Result<String> {
    create_reporting(ws, project, new, runtime, &mut |_| {})
}

fn create_reporting(
    ws: &Workspace,
    project: &str,
    new: &NewProjectDatabase,
    runtime: &Runtime,
    progress: &mut dyn FnMut(Preparing),
) -> Result<String> {
    // Customizations are installed afterwards, once the database knows where
    // they are: a new database has no addons path of its own yet.
    let created = runtime.create_database(&NewDatabase {
        label: new.label.clone(),
        version: new.version.clone(),
        modules: new.apps.clone(),
        demo_data: new.demo_data,
        enterprise: new.enterprise,
    })?;
    let name = created.name;
    link_database(ws, project, &name)?;
    set_included(
        ws,
        project,
        &name,
        Customization::ClientModules,
        new.client_modules,
    )?;
    set_included(ws, project, &name, Customization::Studio, new.studio)?;
    let database = linked(ws, project, &name)?;
    install_customizations(
        ws,
        project,
        &database,
        runtime,
        Updates::MissingOnly,
        progress,
    )?;
    Ok(name)
}

/// Make one of the project's databases the one new chats use.
///
/// # Errors
/// The database is not one of the project's.
pub fn set_default(ws: &Workspace, project: &str, database: &str) -> Result<()> {
    project_context::set_default_database(ws, project, database)
}

/// Drop one of the project's databases and remove it from the project.
///
/// # Errors
/// The database is not the project's, or Odoo could not drop it.
pub fn delete(ws: &Workspace, project: &str, database: &str, runtime: &Runtime) -> Result<()> {
    ensure!(
        project_context::linked_databases(ws, project)?
            .iter()
            .any(|d| d.name == database),
        "This database is not in the project."
    );
    runtime.delete_database(database)?;
    project_context::unlink_database(ws, project, database)
}

/// Install a customization on some of the project's databases. It is never
/// uninstalled: removing custom modules from Odoo can leave broken data.
///
/// # Errors
/// One or more databases could not be updated; each is named in the error.
pub fn install_on(
    ws: &Workspace,
    project: &str,
    databases: &[String],
    customization: Customization,
    runtime: &Runtime,
) -> Result<()> {
    for db in databases {
        set_included(ws, project, db, customization, true)?;
    }
    let mut errors = Vec::new();
    for db in databases {
        let done = linked(ws, project, db).and_then(|d| {
            install_customizations(ws, project, &d, runtime, Updates::AlsoChanged, &mut |_| {})
        });
        if let Err(e) = done {
            errors.push(format!("{db}: {e:#}"));
        }
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

/// Put what each database of the project should get on it, installing what it
/// lacks.
///
/// # Errors
/// One or more databases could not be updated; each is named in the error.
pub fn install_on_all(ws: &Workspace, project: &str, runtime: &Runtime) -> Result<()> {
    let mut errors = Vec::new();
    for db in linked_databases(ws, project)? {
        let done =
            install_customizations(ws, project, &db, runtime, Updates::MissingOnly, &mut |_| {});
        if let Err(e) = done {
            errors.push(format!("{}: {e:#}", db.name));
        }
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

/// The owner name under which a database outside projects gets client modules
/// and Studio customizations: every function taking a project accepts it.
///
/// # Errors
/// The database belongs to a project, or its store cannot be made.
pub fn own_customizations(ws: &Workspace, database: &str) -> Result<String> {
    if let Some(project) = project_context::owner_of(ws, database)? {
        anyhow::bail!("This database belongs to the project {project}.");
    }
    let owner = format!("{}{database}", crate::workspace::DATABASE_OWNER);
    link_database(ws, &owner, database)?;
    Ok(owner)
}

/// Every database that belongs to a project, with its project.
///
/// # Errors
/// The projects cannot be read.
pub fn owners(ws: &Workspace) -> Result<std::collections::BTreeMap<String, String>> {
    let mut owners = std::collections::BTreeMap::new();
    for project in project_context::projects(ws)? {
        for db in linked_databases(ws, &project)? {
            owners.entry(db.name).or_insert_with(|| project.clone());
        }
    }
    Ok(owners)
}

/// Older versions let a database be linked to several projects. Keep each such
/// database in the first project (in the sidebar's order) and remove it from the
/// others; returns one note per project that lost one.
///
/// # Errors
/// The projects cannot be read or written.
pub fn give_shared_databases_one_project(ws: &Workspace) -> Result<Vec<String>> {
    let mut owners: Vec<(String, String)> = Vec::new();
    let mut notes = Vec::new();
    for project in project_context::projects(ws)? {
        for db in linked_databases(ws, &project)? {
            match owners.iter().find(|(name, _)| *name == db.name) {
                Some((_, owner)) => {
                    project_context::unlink_database(ws, &project, &db.name)?;
                    notes.push(format!(
                        "{} now belongs only to the project {owner}; it was removed from {project}.",
                        db.name
                    ));
                }
                None => owners.push((db.name, project.clone())),
            }
        }
    }
    Ok(notes)
}

/// The Odoo version the client modules are written for, read from the
/// `version` of their manifests (e.g. `17.0.1.2.0` is for 17.0).
///
/// # Errors
/// The project's context folder cannot be found.
pub fn client_modules_version(ws: &Workspace, project: &str) -> Result<VersionGuess> {
    let mut versions: Vec<String> = client_module_dirs(ws, project)?
        .iter()
        .filter_map(|dir| fs::read_to_string(dir.join("__manifest__.py")).ok())
        .filter_map(|manifest| odoo_version(&manifest))
        .collect();
    versions.sort();
    versions.dedup();
    Ok(match versions.len() {
        0 => VersionGuess::Unknown,
        1 => VersionGuess::One(versions.remove(0)),
        _ => VersionGuess::Mixed(versions),
    })
}

/// Delete the project and its databases: they belong to no other project.
///
/// # Errors
/// A database or the project could not be deleted; the others still are.
pub fn delete_project(ws: &Workspace, project: &str, runtime: &Runtime) -> Result<()> {
    let mut errors = Vec::new();
    for db in linked_databases(ws, project)? {
        if let Err(e) = runtime.delete_database(&db.name) {
            errors.push(format!("{}: {e:#}", db.name));
        }
    }
    if let Err(e) = ws.delete_project(project) {
        errors.push(format!("{e:#}"));
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

/// The chat's database when it is one of the project's; else the project's
/// default database. The chat is pointed at it.
fn chat_database(
    ws: &Workspace,
    project: &str,
    chat: &str,
    runtime: &Runtime,
) -> Result<LinkedDatabase> {
    let existing = runtime.databases()?;
    let databases: Vec<LinkedDatabase> = linked_databases(ws, project)?
        .into_iter()
        .filter(|d| existing.contains(&d.name))
        .collect();
    let meta = ws.session(chat)?;
    if let Some(current) = databases
        .iter()
        .find(|d| meta.database.as_ref() == Some(&d.name))
    {
        return Ok(current.clone());
    }
    let database = match databases
        .iter()
        .find(|d| d.is_default)
        .or(databases.first())
    {
        Some(default) => default.clone(),
        None => return Err(NoDatabaseYet.into()),
    };
    ws.set_database(chat, Some(&database.name))?;
    Ok(database)
}

/// The database made for a project that has none: the client's setup when the
/// client gave customizations, standard Odoo otherwise.
fn first_database(
    ws: &Workspace,
    project: &str,
    version: &str,
    demo_data: bool,
) -> Result<NewProjectDatabase> {
    let customized = !client_module_dirs(ws, project)?.is_empty()
        || !project_context::read(ws, project)?.modules.is_empty();
    let label = if customized {
        format!("{project} client setup")
    } else {
        format!("{project} standard")
    };
    Ok(NewProjectDatabase {
        label,
        version: version.to_string(),
        enterprise: false,
        demo_data,
        apps: Vec::new(),
        client_modules: true,
        studio: true,
    })
}

fn linked(ws: &Workspace, project: &str, database: &str) -> Result<LinkedDatabase> {
    linked_databases(ws, project)?
        .into_iter()
        .find(|d| d.name == database)
        .ok_or_else(|| anyhow::anyhow!("{database} is not one of the project's databases."))
}

/// Whether installing also updates the modules whose files changed: only when
/// the person asks, never as a side effect of adding modules or using Odoo.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Updates {
    MissingOnly,
    AlsoChanged,
}

/// Bring a database in line with what it gets: put the customizations on its
/// addons path, install what it lacks and, when asked, update what changed. A
/// module that cannot work there is left out so the others still install.
fn install_customizations(
    ws: &Workspace,
    project: &str,
    database: &LinkedDatabase,
    runtime: &Runtime,
    updates: Updates,
    progress: &mut dyn FnMut(Preparing),
) -> Result<()> {
    let info = runtime.database_info(&database.name)?;
    let modules = project_modules(ws, project)?;
    let available = available_modules(runtime, &info, &modules);
    let target = Target {
        version: &info.version,
        available: &available,
    };
    let workable: Vec<&ProjectModule> = modules
        .iter()
        .filter(|m| gets(database, m.customization) && blocker(m, &target).is_none())
        .collect();
    let mut folders: Vec<std::path::PathBuf> = workable
        .iter()
        .filter_map(|m| m.dir.parent().map(std::path::Path::to_path_buf))
        .collect();
    folders.dedup();
    runtime.set_extra_addons(&database.name, &folders)?;

    let installed = runtime.installed_modules(&database.name)?;
    let mut record = InstallRecord::load(ws, project, &database.name)?;
    let (present, missing): (Vec<&ProjectModule>, Vec<&ProjectModule>) = workable
        .into_iter()
        .partition(|m| installed.contains(&m.name));
    let changed: Vec<&ProjectModule> = present
        .into_iter()
        .filter(|m| match record.installed.get(&m.name) {
            Some(stamp) => *stamp != m.stamp,
            None => {
                // Installed before the app kept records: taken as it is now.
                record.done(&m.name, &m.stamp);
                false
            }
        })
        .collect();
    // One module per call: the chat can count them, and one that fails does
    // not stop the others.
    let mut installing = Ok(());
    for (i, module) in missing.iter().enumerate() {
        progress(Preparing::InstallingModules {
            done: i + 1,
            total: missing.len(),
        });
        let done = run_and_record(&mut record, &[module], |names| {
            runtime.install_missing(&database.name, names)
        });
        installing = installing.and(done);
    }
    let updating = if updates == Updates::AlsoChanged {
        run_and_record(&mut record, &changed, |names| {
            runtime.update_modules(&database.name, names)
        })
    } else {
        Ok(())
    };
    record.save(ws, project, &database.name)?;
    installing.and(updating)
}

/// Non-blank lines in a module's code and data files, the way consultants
/// size a customization.
fn lines_of_code(dir: &std::path::Path) -> u64 {
    const CODE: [&str; 7] = ["py", "xml", "js", "csv", "scss", "css", "html"];
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| e.path())
        .map(|path| {
            if path.is_dir() {
                lines_of_code(&path)
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| CODE.contains(&e))
            {
                fs::read_to_string(&path)
                    .map(|t| t.lines().filter(|l| !l.trim().is_empty()).count() as u64)
                    .unwrap_or(0)
            } else {
                0
            }
        })
        .sum()
}

/// Run one odoo-bin call on the modules and record the outcome for each.
fn run_and_record(
    record: &mut InstallRecord,
    modules: &[&ProjectModule],
    run: impl FnOnce(&[String]) -> Result<()>,
) -> Result<()> {
    if modules.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = modules.iter().map(|m| m.name.clone()).collect();
    match run(&names) {
        Ok(()) => {
            modules.iter().for_each(|m| record.done(&m.name, &m.stamp));
            Ok(())
        }
        Err(e) => {
            let message = format!("{e:#}");
            modules
                .iter()
                .for_each(|m| record.failed(&m.name, &message));
            Err(e)
        }
    }
}

fn gets(database: &LinkedDatabase, customization: Customization) -> bool {
    match customization {
        Customization::ClientModules => database.client_modules,
        Customization::Studio => database.studio,
    }
}

/// What a client module may depend on there: Odoo's own modules and the client's.
fn available_modules(
    runtime: &Runtime,
    info: &odoo_runtime::runtime::DatabaseInfo,
    modules: &[ProjectModule],
) -> Vec<String> {
    let mut available = runtime.standard_modules(&info.version, info.enterprise);
    available.push("base".into());
    available.extend(modules.iter().map(|m| m.name.clone()));
    available
}

/// The state that needs the person more, for a one-line summary.
fn worse(a: ModuleState, b: ModuleState) -> ModuleState {
    fn rank(s: &ModuleState) -> u8 {
        match s {
            ModuleState::UpToDate => 0,
            ModuleState::RemovedFromFolder => 1,
            ModuleState::UpdateReady => 2,
            ModuleState::NotInstalled => 3,
            ModuleState::CantInstall { .. } => 4,
        }
    }
    if rank(&b) > rank(&a) {
        b
    } else {
        a
    }
}
