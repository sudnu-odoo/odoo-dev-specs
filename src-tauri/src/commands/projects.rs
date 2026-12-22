use super::databases::with_odoo;
use super::{with_workspace, AppState, CmdResult};
use specs_core::project_databases::{
    self, Customization, NewProjectDatabase, ProjectDatabase, VersionGuess,
};
use specs_core::workspace::ProjectInfo;
use tauri::State;

#[tauri::command]
pub async fn list_projects(state: State<'_, AppState>) -> CmdResult<Vec<ProjectInfo>> {
    with_workspace(&state, move |workspace| workspace.list()).await
}

#[tauri::command]
pub async fn create_project(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    with_workspace(&state, move |workspace| workspace.create_project(&name)).await
}

#[tauri::command]
pub async fn pin_project(
    state: State<'_, AppState>,
    project: String,
    pinned: bool,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace.pin_project(&project, pinned)
    })
    .await
}

#[tauri::command]
pub async fn delete_project(state: State<'_, AppState>, project: String) -> CmdResult<()> {
    let projects = with_workspace(&state, |workspace| workspace.list()).await?;
    let sessions = projects
        .iter()
        .find(|p| p.name == project)
        .map(|p| p.sessions.as_slice())
        .unwrap_or_default();
    let ids: Vec<String> = sessions.iter().map(|s| s.id.clone()).collect();
    let Some(reservation) = state.running.reserve(&ids) else {
        return Err("Stop the assistant before deleting this project.".into());
    };
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| {
        let _reservation = reservation;
        specs_core::project_databases::delete_project(&ws, &project, o)
    })
    .await
}

/// Rename a project; refused while one of its sessions is running, since the
/// assistant works in the session's folder.
#[tauri::command]
pub async fn rename_project(
    state: State<'_, AppState>,
    project: String,
    name: String,
) -> CmdResult<()> {
    let projects = with_workspace(&state, |workspace| workspace.list()).await?;
    let ids: Vec<String> = projects
        .iter()
        .filter(|p| p.name == project)
        .flat_map(|p| p.sessions.iter().map(|s| s.id.clone()))
        .collect();
    let Some(reservation) = state.running.reserve(&ids) else {
        return Err("Stop the assistant before renaming this project.".into());
    };
    with_workspace(&state, move |workspace| {
        let _reservation = reservation;
        workspace.rename_project(&project, &name)
    })
    .await
}

#[tauri::command]
pub async fn set_project_description(
    state: State<'_, AppState>,
    project: String,
    text: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::set_description(workspace, &project, &text)
    })
    .await
}

#[tauri::command]
pub async fn project_context(
    state: State<'_, AppState>,
    project: String,
) -> CmdResult<specs_core::project_context::ProjectContext> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::read(workspace, &project)
    })
    .await
}

#[tauri::command]
pub async fn set_project_instructions(
    state: State<'_, AppState>,
    project: String,
    text: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::set_instructions(workspace, &project, &text)
    })
    .await
}

#[tauri::command]
pub async fn add_project_file(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<specs_core::project_context::ContextFile> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::add_file(workspace, &project, &path)
    })
    .await
}

/// Open a project file (or a session's, with `session_id`) in the computer's default app.
#[tauri::command]
pub async fn launch_project_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    project: String,
    session_id: Option<String>,
    output: Option<bool>,
    name: String,
) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let path = with_workspace(&state, move |workspace| {
        specs_core::project_context::file_path(
            workspace,
            &project,
            session_id.as_deref(),
            output.unwrap_or(false),
            &name,
        )
    })
    .await?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("Could not open the file: {e}"))
}

/// A thumbnail of a project file as a data URL, when it is a picture or a PDF.
#[tauri::command]
pub async fn project_file_preview(
    state: State<'_, AppState>,
    project: String,
    name: String,
) -> CmdResult<Option<String>> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::file_preview(workspace, &project, &name, &Default::default())
    })
    .await
}

#[tauri::command]
pub async fn remove_project_file(
    state: State<'_, AppState>,
    project: String,
    name: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::remove_file(workspace, &project, &name)
    })
    .await
}

/// Add the client's custom modules from a folder, without customer records.
#[tauri::command]
pub async fn import_project_modules(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<Vec<specs_core::project_context::ContextModule>> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::import_modules(workspace, &project, &path)
    })
    .await
}

/// Import the client's Studio export; it replaces the previous one.
#[tauri::command]
pub async fn import_project_studio(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<Vec<specs_core::project_context::ContextModule>> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::import_studio(workspace, &project, &path)
    })
    .await
}

/// Remove one line of the project's memory (the assistant writes it).
#[tauri::command]
pub async fn forget_project_memory(
    state: State<'_, AppState>,
    project: String,
    line: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::forget_memory(workspace, &project, &line)
    })
    .await
}

#[tauri::command]
pub async fn project_databases(
    state: State<'_, AppState>,
    project: String,
) -> CmdResult<Vec<ProjectDatabase>> {
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| project_databases::list(&ws, &project, o)).await
}

/// Drop one of the project's databases.
#[tauri::command]
pub async fn delete_project_database(
    state: State<'_, AppState>,
    project: String,
    database: String,
) -> CmdResult<()> {
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| {
        project_databases::delete(&ws, &project, &database, o)
    })
    .await
}

/// Make a database in the project (can take minutes).
#[tauri::command]
pub async fn create_project_database(
    state: State<'_, AppState>,
    project: String,
    database: NewProjectDatabase,
) -> CmdResult<String> {
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| {
        project_databases::create(&ws, &project, &database, o)
    })
    .await
}

#[tauri::command]
pub async fn set_default_project_database(
    state: State<'_, AppState>,
    project: String,
    database: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        project_databases::set_default(workspace, &project, &database)
    })
    .await
}

/// Install client modules or Studio customizations on some of the project's
/// databases (can take minutes).
#[tauri::command]
pub async fn install_project_customization(
    state: State<'_, AppState>,
    project: String,
    databases: Vec<String>,
    customization: Customization,
) -> CmdResult<()> {
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| {
        project_databases::install_on(&ws, &project, &databases, customization, o)
    })
    .await
}

/// Every database that belongs to a project, with its project: chats pick only
/// from their project's databases.
#[tauri::command]
pub async fn database_projects(
    state: State<'_, AppState>,
) -> CmdResult<std::collections::BTreeMap<String, String>> {
    with_workspace(&state, project_databases::owners).await
}

/// The owner name under which a database outside projects gets client modules
/// and Studio customizations; the project commands accept it.
#[tauri::command]
pub async fn own_database_customizations(
    state: State<'_, AppState>,
    database: String,
) -> CmdResult<String> {
    with_workspace(&state, move |ws| {
        project_databases::own_customizations(ws, &database)
    })
    .await
}

/// The Odoo version the client modules are written for, to suggest for a new
/// database.
#[tauri::command]
pub async fn client_modules_version(
    state: State<'_, AppState>,
    project: String,
) -> CmdResult<VersionGuess> {
    with_workspace(&state, move |workspace| {
        project_databases::client_modules_version(workspace, &project)
    })
    .await
}

/// Link a folder of the client's modules (an Odoo.sh repository).
#[tauri::command]
pub async fn add_project_module_folder(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<specs_core::project_context::ModuleFolder> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::add_module_folder(workspace, &project, &path)
    })
    .await
}

#[tauri::command]
pub async fn remove_project_module_folder(
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::remove_module_folder(workspace, &project, &path)
    })
    .await
}

#[tauri::command]
pub async fn leave_out_project_module(
    state: State<'_, AppState>,
    project: String,
    path: String,
    module: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::leave_out_module(workspace, &project, &path, &module)
    })
    .await
}

/// Install the project's customizations on the databases that get them, right
/// after they were added or imported (can take minutes). A project without a
/// database gets none: the first is made when the AI needs Odoo.
#[tauri::command]
pub async fn install_project_modules(state: State<'_, AppState>, project: String) -> CmdResult<()> {
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| {
        project_databases::install_on_all(&ws, &project, o)
    })
    .await
}

#[tauri::command]
pub async fn project_overview(
    state: State<'_, AppState>,
    project: String,
) -> CmdResult<specs_core::project_context::ProjectOverview> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::overview(workspace, &project)
    })
    .await
}

/// A project's file, or a session's (`session_id`), for the viewer.
#[tauri::command]
pub async fn open_project_file(
    state: State<'_, AppState>,
    project: String,
    session_id: Option<String>,
    output: Option<bool>,
    name: String,
) -> CmdResult<specs_core::project_context::FileContent> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::open_file(
            workspace,
            &project,
            session_id.as_deref(),
            output.unwrap_or(false),
            &name,
        )
    })
    .await
}

#[tauri::command]
pub async fn remove_project_module(
    state: State<'_, AppState>,
    project: String,
    name: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::remove_module(workspace, &project, &name)
    })
    .await
}
