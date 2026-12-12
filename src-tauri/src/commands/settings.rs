use super::{blocking, user_error, AppState, CmdResult};
use odoo_runtime::doctor::{self, Report};
use specs_core::settings::Settings;
use tauri::State;

/// Write a file chosen by the user through the native save dialog.
/// The path always comes from the dialog, never from the AI.
#[tauri::command]
pub async fn write_file(path: String, contents: Vec<u8>) -> CmdResult<()> {
    blocking(move || {
        std::fs::write(&path, contents).map_err(|e| format!("Could not save {path}: {e}"))
    })
    .await?
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    let settings = state.settings.clone();
    blocking(move || settings.load()).await
}

#[tauri::command]
pub async fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
    let store = state.settings.clone();
    blocking(move || store.save(&settings))
        .await?
        .map_err(user_error)
}

/// The first-run / Settings environment report: the system's programs as the
/// setup screen sees them, the Odoo source and the AI assistants.
#[tauri::command]
pub async fn check_environment(state: State<'_, AppState>) -> CmdResult<Report> {
    let (setup, odoo, providers) = (
        state.setup.clone(),
        state.odoo.clone(),
        state.providers.clone(),
    );
    blocking(move || {
        let system = odoo_runtime::system::report(&(setup.hooks.probe)());
        let probe = doctor::Probe {
            odoo_sources: odoo.source_dirs(),
            assistants: providers()
                .into_iter()
                .filter(|p| p.installed)
                .map(|p| p.name)
                .collect(),
        };
        doctor::check(&system, &probe)
    })
    .await
}
