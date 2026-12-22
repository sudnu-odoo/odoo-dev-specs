//! A project's databases: the local Odoo databases that belong to one project
//! (see `docs/adr/0001-project-owned-databases.md`), and how a chat of the project
//! gets one ready with the client modules installed.

use anyhow::{ensure, Result};
use odoo_runtime::runtime::{NewDatabase, Runtime};

use crate::project_context::{self, addons, link_database, sync_addons};
use crate::workspace::Workspace;

/// How a project database is made when a chat needs one and the project has none.
pub struct DatabaseDefaults {
    /// Used when the chat has no Odoo version of its own.
    pub version: String,
    pub demo_data: bool,
}

/// The project database a chat will run on, ready for an AI turn.
pub struct PreparedDatabase {
    pub database: String,
    /// What went wrong without stopping the turn, e.g. a client module whose
    /// copy could not be refreshed and is installed from its last copy.
    pub problems: Vec<String>,
}

/// Get the chat's project database ready for an AI turn: the chat runs on one of
/// its project's databases (one is made when the project has none), and that
/// database has the client modules on its addons path and installed.
///
/// # Errors
/// The chat is not in a project, or the database cannot be made or the client
/// modules cannot be installed on it.
pub fn prepare_chat_database(
    ws: &Workspace,
    chat: &str,
    runtime: &Runtime,
    defaults: &DatabaseDefaults,
) -> Result<PreparedDatabase> {
    let project = ws.project_of(chat)?;
    ensure!(!project.trim().is_empty(), "This chat is not in a project.");
    let problems = sync_addons(ws, &project)?;
    let database = chat_database(ws, &project, chat, runtime, defaults)?;
    install_client_modules(ws, &project, &database, runtime)?;
    Ok(PreparedDatabase { database, problems })
}

/// Put the client modules on every database of the project and install those a
/// database lacks.
///
/// # Errors
/// One or more databases could not be updated; each is named in the error.
pub fn install_on_all(ws: &Workspace, project: &str, runtime: &Runtime) -> Result<()> {
    // Installed from the last good copy, but the person should know it is old.
    let mut errors = sync_addons(ws, project)?;
    for db in project_context::read(ws, project)?.databases {
        if let Err(e) = install_client_modules(ws, project, &db, runtime) {
            errors.push(format!("{db}: {e:#}"));
        }
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

/// The chat's database when it is one of the project's; else the project's
/// first database, made when there is none. The chat is pointed at it.
fn chat_database(
    ws: &Workspace,
    project: &str,
    chat: &str,
    runtime: &Runtime,
    defaults: &DatabaseDefaults,
) -> Result<String> {
    let existing = runtime.databases()?;
    let databases: Vec<String> = project_context::read(ws, project)?
        .databases
        .into_iter()
        .filter(|d| existing.contains(d))
        .collect();
    let meta = ws.session(chat)?;
    if let Some(current) = meta.database.filter(|d| databases.contains(d)) {
        return Ok(current);
    }
    let database = match databases.into_iter().next() {
        Some(first) => first,
        None => {
            let version = meta.version.unwrap_or_else(|| defaults.version.clone());
            create_project_database(ws, project, &version, defaults.demo_data, runtime)?
        }
    };
    ws.set_database(chat, Some(&database))?;
    Ok(database)
}

fn create_project_database(
    ws: &Workspace,
    project: &str,
    version: &str,
    demo_data: bool,
    runtime: &Runtime,
) -> Result<String> {
    let has_client_modules = !addons(ws, project)?.modules.is_empty();
    let label = if has_client_modules {
        format!("{project} client setup")
    } else {
        format!("{project} standard")
    };
    // Client modules are installed afterwards, once the database knows where
    // they are: a new database has no addons path of its own yet.
    let created = runtime.create_database(&NewDatabase {
        label,
        version: version.to_string(),
        modules: Vec::new(),
        demo_data,
        enterprise: false,
    })?;
    link_database(ws, project, &created.name)?;
    Ok(created.name)
}

fn install_client_modules(
    ws: &Workspace,
    project: &str,
    database: &str,
    runtime: &Runtime,
) -> Result<()> {
    let addons = addons(ws, project)?;
    runtime.set_extra_addons(database, &addons.folders)?;
    runtime.install_missing(database, &addons.modules)
}
