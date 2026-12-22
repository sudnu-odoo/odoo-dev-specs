mod commands;
mod diagram_window;
mod environment;
mod setup;
mod update;

pub use commands::{register, AppState, ChatEventPayload, CHAT_EVENT};
pub use diagram_window::{DIAGRAM_DOCKED_EVENT, DIAGRAM_SESSION_EVENT, DIAGRAM_WINDOW};
pub use environment::provider_status;
pub use setup::{GithubStatus, MachineHooks, SETUP_EVENT};

use odoo_runtime::runtime::{Runtime, Tools};
use specs_core::assistant::AssistantConfig;
use specs_core::locate::locate;
use specs_core::settings::SettingsStore;
use specs_core::workspace::Workspace;

/// How the assistants run on this machine, with the Odoo source as read-only context.
fn assistant_config(settings: &specs_core::settings::Settings) -> AssistantConfig {
    // Each turn picks the CLI of its provider; this is only the starting point.
    let program = locate("claude").unwrap_or_else(|| "claude".into());
    let diagram_tools = sibling_program("specs-mcp");
    let runtime_dir = Runtime::default_root();
    eprintln!(
        "claude: {} (diagram tools: {diagram_tools:?}, odoo runtime: {})",
        program.display(),
        runtime_dir.display()
    );
    AssistantConfig {
        program,
        provider: settings.provider,
        // Filled per message from the downloaded sources (see specs_core::turn).
        read_dirs: vec![],
        model: None,
        effort: None,
        diagram_tools,
        runtime_dir: Some(runtime_dir),
        demo_data: settings.demo_data,
        default_version: settings.default_version.clone(),
    }
}

/// Odoo servers started for screenshots keep running between chat turns; stop
/// them when the app closes.
fn stop_odoo_servers() {
    if let Err(e) = Runtime::new(Runtime::default_root(), Tools::default()).stop_all() {
        eprintln!("could not stop the local Odoo servers: {e:#}");
    }
}

/// Databases linked to several projects by older versions now belong to one
/// (see `docs/adr/0001-project-owned-databases.md`).
fn give_shared_databases_one_project(workspace: std::sync::Arc<Workspace>) {
    std::thread::spawn(move || {
        match specs_core::project_databases::give_shared_databases_one_project(&workspace) {
            Ok(notes) => notes.iter().for_each(|n| eprintln!("{n}")),
            Err(e) => eprintln!("could not check the projects' databases: {e:#}"),
        }
    });
}

/// A helper program shipped next to the app's own executable.
fn sibling_program(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::current_exe().ok()?.parent()?.join(name);
    path.is_file().then_some(path)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let settings = SettingsStore::new(SettingsStore::default_path());
    let assistant = assistant_config(&settings.load());
    let state = AppState::new(
        Workspace::new(Workspace::default_root()),
        assistant,
        settings,
    );
    setup::start_upkeep(state.odoo.clone());
    give_shared_databases_one_project(state.workspace.clone());
    register(tauri::Builder::default(), state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .build(tauri::generate_context!())
        .expect("error while starting Odoo Dev Specs")
        .run(move |_, event| {
            if let tauri::RunEvent::Exit = event {
                stop_odoo_servers();
            }
        });
}
