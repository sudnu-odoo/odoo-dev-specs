use super::{AppState, CmdResult};
use odoo_runtime::runtime::{DatabaseInfo, NewDatabase, Runtime as OdooRuntime};
use serde::Serialize;
use tauri::State;

/// What the "New database" form starts with for a version.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct DatabaseForm {
    /// The next free name, e.g. "db-19-3".
    pub suggested_label: String,
    pub enterprise_available: bool,
}

/// Run a database action off the UI thread; creating one can take minutes.
pub(super) async fn with_odoo<T: Send + 'static>(
    state: &AppState,
    action: impl FnOnce(&OdooRuntime) -> anyhow::Result<T> + Send + 'static,
) -> CmdResult<T> {
    let odoo = state.odoo.clone();
    tauri::async_runtime::spawn_blocking(move || action(&odoo))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn list_databases(state: State<'_, AppState>) -> CmdResult<Vec<DatabaseInfo>> {
    with_odoo(&state, |o| o.list_databases()).await
}

#[tauri::command]
pub async fn create_database(
    state: State<'_, AppState>,
    database: NewDatabase,
) -> CmdResult<DatabaseInfo> {
    with_odoo(&state, move |o| o.create_database(&database)).await
}

#[tauri::command]
pub async fn database_form(state: State<'_, AppState>, version: String) -> CmdResult<DatabaseForm> {
    with_odoo(&state, move |o| {
        Ok(DatabaseForm {
            suggested_label: o.suggested_label(&version)?,
            enterprise_available: o.enterprise_available(&version),
        })
    })
    .await
}

#[tauri::command]
pub async fn rename_database(
    state: State<'_, AppState>,
    name: String,
    label: String,
) -> CmdResult<()> {
    with_odoo(&state, move |o| o.rename_database(&name, &label)).await
}

#[tauri::command]
pub async fn duplicate_database(
    state: State<'_, AppState>,
    name: String,
    label: String,
) -> CmdResult<DatabaseInfo> {
    with_odoo(&state, move |o| o.duplicate_database(&name, &label)).await
}

#[tauri::command]
pub async fn reset_database(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    with_odoo(&state, move |o| o.reset_database(&name)).await
}

#[tauri::command]
pub async fn delete_database(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    with_odoo(&state, move |o| o.delete_database(&name)).await
}

/// Start the database's Odoo (if needed) and return the address to open.
#[tauri::command]
pub async fn start_database(state: State<'_, AppState>, name: String) -> CmdResult<String> {
    with_odoo(&state, move |o| o.open_database(&name)).await
}

#[tauri::command]
pub async fn stop_database(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    with_odoo(&state, move |o| o.stop_database(&name)).await
}
