use super::databases::with_odoo;
use super::{with_workspace, AppState, CmdResult};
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
    with_workspace(&state, move |workspace| {
        let _reservation = reservation;
        workspace.delete_project(&project)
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
pub async fn link_project_database(
    state: State<'_, AppState>,
    project: String,
    database: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::link_database(workspace, &project, &database)
    })
    .await
}

#[tauri::command]
pub async fn unlink_project_database(
    state: State<'_, AppState>,
    project: String,
    database: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::unlink_database(workspace, &project, &database)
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

/// Install the project's modules into each of its databases (can take minutes).
#[tauri::command]
pub async fn install_project_modules(state: State<'_, AppState>, project: String) -> CmdResult<()> {
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| {
        specs_core::project_databases::install_on_all(&ws, &project, o)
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
    name: String,
) -> CmdResult<specs_core::project_context::FileContent> {
    with_workspace(&state, move |workspace| {
        specs_core::project_context::open_file(workspace, &project, session_id.as_deref(), &name)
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
