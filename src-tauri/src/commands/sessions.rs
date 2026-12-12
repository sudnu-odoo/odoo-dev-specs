use super::{with_workspace, AppState, CmdResult};
use serde::Serialize;
use specs_core::transcript::TranscriptEntry;
use specs_core::workspace::SessionMeta;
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
        workspace.create_session(&project, &title, "claude")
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
    project: String,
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
        workspace.rename_session(&project, &session_id, &title)
    })
    .await
}

#[tauri::command]
pub async fn delete_session(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
) -> CmdResult<()> {
    let reservation = reserve(
        &state,
        &session_id,
        "Stop the assistant before deleting this session.",
    )?;
    with_workspace(&state, move |workspace| {
        let _reservation = reservation;
        workspace.delete_session(&project, &session_id)
    })
    .await
}

#[tauri::command]
pub async fn load_session(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
) -> CmdResult<SessionData> {
    with_workspace(&state, move |workspace| {
        Ok(SessionData {
            meta: workspace.session(&project, &session_id)?,
            scene: workspace.read_scene(&project, &session_id)?,
            transcript: workspace.read_transcript(&project, &session_id)?,
        })
    })
    .await
}

#[tauri::command]
pub async fn load_scene(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
) -> CmdResult<String> {
    with_workspace(&state, move |workspace| {
        workspace.read_scene(&project, &session_id)
    })
    .await
}

#[tauri::command]
pub async fn save_scene(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    scene: String,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace.write_scene(&project, &session_id, &scene)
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
    project: String,
    session_id: String,
    hosting: Option<String>,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace
            .set_hosting(&project, &session_id, hosting.as_deref())
            .map(|_| ())
    })
    .await
}

/// Set the client's Odoo version for this session (e.g. "19.0", "saas-19.2").
#[tauri::command]
pub async fn set_session_version(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    version: Option<String>,
) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        workspace
            .set_version(&project, &session_id, version.as_deref())
            .map(|_| ())
    })
    .await
}

/// Choose the database a session's screenshots use (`None` = Auto).
#[tauri::command]
pub async fn set_session_database(
    state: State<'_, AppState>,
    project: String,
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
        workspace.set_database(&project, &session_id, database.as_deref())
    })
    .await
}
