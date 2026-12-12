//! Desktop IPC registration. Feature modules own their command handlers.

mod chat;
mod databases;
mod projects;
mod providers;
mod running;
mod sessions;
mod settings;
mod state;

use crate::diagram_window;
pub use chat::{ChatEventPayload, CHAT_EVENT};
pub use state::AppState;
use tauri::Runtime;

type CmdResult<T> = Result<T, String>;

fn user_error(e: anyhow::Error) -> String {
    e.to_string()
}

async fn with_workspace<T: Send + 'static>(
    state: &AppState,
    action: impl FnOnce(&specs_core::workspace::Workspace) -> anyhow::Result<T> + Send + 'static,
) -> CmdResult<T> {
    let workspace = state.workspace.clone();
    tauri::async_runtime::spawn_blocking(move || action(&workspace))
        .await
        .map_err(|error| error.to_string())?
        .map_err(user_error)
}

/// Register state and every command on a builder (shared by the app and tests).
pub fn register<R: Runtime>(builder: tauri::Builder<R>, state: AppState) -> tauri::Builder<R> {
    builder
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            projects::list_projects,
            projects::create_project,
            sessions::create_session,
            sessions::rename_session,
            sessions::delete_session,
            projects::delete_project,
            sessions::move_session,
            sessions::pin_session,
            projects::pin_project,
            projects::project_context,
            projects::import_project_studio,
            projects::forget_project_memory,
            projects::link_project_database,
            projects::unlink_project_database,
            projects::add_project_module_folder,
            projects::remove_project_module_folder,
            projects::leave_out_project_module,
            projects::install_project_modules,
            projects::set_project_instructions,
            projects::add_project_file,
            projects::remove_project_file,
            projects::import_project_modules,
            projects::remove_project_module,
            projects::project_overview,
            projects::open_project_file,
            sessions::load_session,
            sessions::load_scene,
            sessions::save_scene,
            chat::send_message,
            chat::attach_file,
            sessions::search_sessions,
            chat::cancel_turn,
            chat::running_sessions,
            settings::write_file,
            settings::get_settings,
            settings::save_settings,
            settings::check_environment,
            providers::list_models,
            providers::provider_status,
            providers::login_provider,
            databases::list_databases,
            databases::database_form,
            databases::create_database,
            databases::rename_database,
            databases::duplicate_database,
            databases::reset_database,
            databases::delete_database,
            databases::start_database,
            databases::stop_database,
            sessions::set_session_database,
            sessions::set_session_hosting,
            sessions::set_session_version,
            crate::update::check_update,
            crate::update::install_update,
            crate::setup::setup_status,
            crate::setup::install_tools,
            crate::setup::repair_postgres,
            crate::setup::forget_source,
            crate::setup::prepare_odoo,
            crate::setup::setup_report,
            crate::setup::download_odoo,
            crate::setup::github_connect,
            crate::setup::use_found_sources,
            crate::setup::use_source_folder,
            crate::setup::github_status_cmd,
            crate::setup::odoo_versions,
            crate::setup::odoo_published_versions,
            crate::setup::remove_odoo_version,
            crate::setup::update_odoo_version,
            crate::setup::use_odoo_folder,
            diagram_window::open_diagram_window,
            diagram_window::dock_diagram_window,
        ])
        .on_window_event(diagram_window::on_window_event)
}
