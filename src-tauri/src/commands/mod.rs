//! Desktop IPC registration. Feature modules own their command handlers.

mod chat;
mod databases;
mod projects;
mod providers;
mod running;
mod sessions;
mod settings;
mod skills;
mod state;
mod usage;

use crate::diagram_window;
pub use chat::{ChatEventPayload, CHAT_EVENT};
pub use state::AppState;
use tauri::Runtime;

type CmdResult<T> = Result<T, String>;

/// How every command reports a failure: the whole context chain ("Could not
/// copy the module: Permission denied"), so the person sees why.
pub(crate) fn user_error(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Run file or process work on the blocking pool: plain commands run on the
/// thread drawing the window, and async ones on the few async workers.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("The background task failed: {e}"))
}

async fn with_workspace<T: Send + 'static>(
    state: &AppState,
    action: impl FnOnce(&specs_core::workspace::Workspace) -> anyhow::Result<T> + Send + 'static,
) -> CmdResult<T> {
    let workspace = state.workspace.clone();
    blocking(move || action(&workspace))
        .await?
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
            projects::project_databases,
            projects::create_project_database,
            projects::delete_project_database,
            projects::set_default_project_database,
            projects::install_project_customization,
            projects::client_modules_version,
            projects::database_projects,
            projects::rename_project,
            projects::set_project_description,
            projects::own_database_customizations,
            projects::add_project_module_folder,
            projects::remove_project_module_folder,
            projects::leave_out_project_module,
            projects::install_project_modules,
            projects::set_project_instructions,
            projects::add_project_file,
            projects::remove_project_file,
            projects::launch_project_file,
            usage::ai_usage,
            skills::list_skills,
            skills::read_skill,
            skills::save_skill,
            skills::delete_skill,
            skills::duplicate_skill,
            skills::export_skill,
            skills::write_skill_with_ai,
            projects::project_file_preview,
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
            sessions::odoo_progress,
            sessions::set_session_access,
            sessions::session_waits_for_database,
            sessions::create_session_database,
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
