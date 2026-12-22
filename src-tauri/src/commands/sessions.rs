use super::{blocking, user_error, with_workspace, AppState, CmdResult};
use serde::Serialize;
use specs_core::project_databases;
use specs_core::providers::Provider;
use specs_core::transcript::TranscriptEntry;
use specs_core::workspace::{Access, Hosting, SessionMeta};
use tauri::State;

use super::running::Reservation;

/// Keep a turn from starting while a command changes the session.
fn reserve(state: &AppState, session_id: &str, busy: &str) -> CmdResult<Reservation> {
    state
        .running
        .reserve(&[session_id.to_string()])
        .ok_or_else(|| busy.to_string())
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct SessionData {
    pub meta: SessionMeta,
    /// The `.excalidraw` JSON, as stored.
    pub scene: String,
    pub transcript: Vec<TranscriptEntry>,
}

#[tauri::command]
pub async fn create_session(
    state: State<'_, AppState>,
    project: String,
    title: String,
) -> CmdResult<SessionMeta> {
    with_workspace(&state, move |workspace| {
        workspace.create_session(&project, &title, Provider::Claude)
    })
    .await
}

/// Put a session in another project ("" = none). Its files stay where they are.
#[tauri::command]
pub async fn move_session(
    state: State<'_, AppState>,
    session_id: String,
    project: String,
) -> CmdResult<()> {
    let reservation = reserve(
        &state,
        &session_id,
        "Stop the assistant before moving this session.",
    )?;
    with_workspace(&state, move |workspace| {
        let _reservation = reservation;
        workspace.move_session(&session_id, &project)
    })
    .await
}

#[tauri::command]
pub async fn pin_session(
    state: State<'_, AppState>,
    session_id: String,
    pinned: bool,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace.pin_session(&session_id, pinned)
    })
    .await
}

#[tauri::command]
pub async fn rename_session(
    state: State<'_, AppState>,
    session_id: String,
    title: String,
) -> CmdResult<SessionMeta> {
    let reservation = reserve(
        &state,
        &session_id,
        "Stop the assistant before renaming this session.",
    )?;
    with_workspace(&state, move |workspace| {
        let _reservation = reservation;
        workspace.rename_session(&session_id, &title)
    })
    .await
}

#[tauri::command]
pub async fn delete_session(state: State<'_, AppState>, session_id: String) -> CmdResult<()> {
    let reservation = reserve(
        &state,
        &session_id,
        "Stop the assistant before deleting this session.",
    )?;
    with_workspace(&state, move |workspace| {
        let _reservation = reservation;
        workspace.delete_session(&session_id)
    })
    .await
}

#[tauri::command]
pub async fn load_session(
    state: State<'_, AppState>,
    session_id: String,
) -> CmdResult<SessionData> {
    with_workspace(&state, move |workspace| {
        Ok(SessionData {
            meta: workspace.session(&session_id)?,
            scene: workspace.read_scene(&session_id)?,
            transcript: workspace.read_transcript(&session_id)?,
        })
    })
    .await
}

#[tauri::command]
pub async fn load_scene(state: State<'_, AppState>, session_id: String) -> CmdResult<String> {
    with_workspace(&state, move |workspace| workspace.read_scene(&session_id)).await
}

#[tauri::command]
pub async fn save_scene(
    state: State<'_, AppState>,
    session_id: String,
    scene: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace.write_scene(&session_id, &scene)
    })
    .await
}

/// Sessions matching a search, by title and by what was said in them (Ctrl+K).
#[tauri::command]
pub async fn search_sessions(
    state: State<'_, AppState>,
    query: String,
) -> CmdResult<Vec<specs_core::search::SearchHit>> {
    with_workspace(&state, move |workspace| {
        specs_core::search::search(workspace, &query, 30)
    })
    .await
}

/// Set where the client's Odoo runs for this session ("online" or "sh").
#[tauri::command]
pub async fn set_session_hosting(
    state: State<'_, AppState>,
    session_id: String,
    hosting: Option<Hosting>,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace.set_hosting(&session_id, hosting).map(|_| ())
    })
    .await
}

/// Set the client's Odoo version for this session (e.g. "19.0", "saas-19.2").
#[tauri::command]
pub async fn set_session_version(
    state: State<'_, AppState>,
    session_id: String,
    version: Option<String>,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace
            .set_version(&session_id, version.as_deref())
            .map(|_| ())
    })
    .await
}

/// Choose the database a session's screenshots use (`None` = Auto).
#[tauri::command]
pub async fn set_session_database(
    state: State<'_, AppState>,
    session_id: String,
    database: Option<String>,
) -> CmdResult<()> {
    let reservation = reserve(
        &state,
        &session_id,
        "Wait until the assistant has finished to change the database.",
    )?;
    with_workspace(&state, move |workspace| {
        let _reservation = reservation;
        workspace.set_database(&session_id, database.as_deref())
    })
    .await
}

/// What the chat's Odoo action is waiting for ("Creating database…"), if anything.
#[tauri::command]
pub async fn odoo_progress(
    state: State<'_, AppState>,
    session_id: String,
) -> CmdResult<Option<String>> {
    with_workspace(&state, move |workspace| {
        let file = workspace
            .session_dir(&session_id)?
            .join(specs_core::project_databases::PROGRESS_FILE);
        Ok(std::fs::read_to_string(file).ok())
    })
    .await
}

/// Choose what the AI may do on the session's database.
#[tauri::command]
pub async fn set_session_access(
    state: State<'_, AppState>,
    session_id: String,
    access: Access,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace.set_access(&session_id, access).map(|_| ())
    })
    .await
}

/// The version the AI asked for when it needed Odoo and the session had no
/// database: the app then asks the person to pick one.
#[tauri::command]
pub async fn session_waits_for_database(
    state: State<'_, AppState>,
    session_id: String,
) -> CmdResult<Option<String>> {
    with_workspace(&state, move |workspace| {
        let file = workspace
            .session_dir(&session_id)?
            .join(project_databases::NEEDS_DATABASE_FILE);
        Ok(std::fs::read_to_string(file).ok())
    })
    .await
}

/// Make the session's database in the version the person picked (can take
/// minutes); progress goes where [`odoo_progress`] reads it.
#[tauri::command]
pub async fn create_session_database(
    state: State<'_, AppState>,
    session_id: String,
    version: String,
) -> CmdResult<String> {
    let _reservation = reserve(
        &state,
        &session_id,
        "Wait for the assistant to finish before creating the database.",
    )?;
    let (ws, odoo, demo_data) = (
        state.workspace.clone(),
        state.odoo.clone(),
        state.settings.load().demo_data,
    );
    blocking(move || {
        let dir = ws.session_dir(&session_id)?;
        let progress_file = dir.join(project_databases::PROGRESS_FILE);
        let made = project_databases::create_session_database(
            &ws,
            &session_id,
            &odoo,
            &version,
            demo_data,
            &mut |p| {
                let _ = std::fs::write(&progress_file, p.to_string());
            },
        );
        let _ = std::fs::remove_file(&progress_file);
        if made.is_ok() {
            let _ = std::fs::remove_file(dir.join(project_databases::NEEDS_DATABASE_FILE));
        }
        made
    })
    .await?
    .map_err(user_error)
}
