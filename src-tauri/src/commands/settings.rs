use super::{user_error, AppState, CmdResult};
use odoo_runtime::doctor::{self, Report};
use specs_core::settings::Settings;
use tauri::State;

/// Write a file chosen by the user through the native save dialog.
/// The path always comes from the dialog, never from the AI.
#[tauri::command]
pub fn write_file(path: String, contents: Vec<u8>) -> CmdResult<()> {
    std::fs::write(&path, contents).map_err(|e| format!("Could not save {path}: {e}"))
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.load()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
    state.settings.save(&settings).map_err(user_error)
}

/// The first-run / Settings environment report (Python, git, PostgreSQL, source, Chrome, AI).
#[tauri::command]
pub fn check_environment(state: State<'_, AppState>) -> Report {
    doctor::check(&(state.probe)())
}
