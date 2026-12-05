//! Tauri commands: thin wrappers over `specs-core`. Errors are returned as
//! plain sentences the UI can show to a business user.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use odoo_runtime::doctor::{self, Probe, Report};
use odoo_runtime::runtime::{DatabaseInfo, NewDatabase, Runtime as OdooRuntime, Tools};
use serde::Serialize;
use specs_core::chat::{self, ClaudeConfig};
use specs_core::events::ChatEvent;
use specs_core::models;
use specs_core::providers::{self, ProviderStatus};
use specs_core::settings::{Provider, Settings, SettingsStore};
use specs_core::transcript::TranscriptEntry;
use specs_core::workspace::{ProjectInfo, SessionMeta, Workspace};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tokio::sync::oneshot;

use crate::diagram_window;

/// Name of the event carrying [`ChatEventPayload`] to the UI.
pub const CHAT_EVENT: &str = "chat-event";

/// Opens a command for the user to follow (a login), or says why it could not.
pub type Launcher = dyn Fn(&[String]) -> Result<(), String> + Send + Sync;

pub struct AppState {
    pub workspace: Arc<Workspace>,
    /// `None` when Claude Code is not installed.
    pub claude: Option<ClaudeConfig>,
    /// Session id -> cancel switch of its running turn. The entry stays until the
    /// turn has really ended (the switch is taken when cancelling), so a new turn
    /// cannot start while the old process is still shutting down.
    pub running: Mutex<HashMap<String, Option<oneshot::Sender<()>>>>,
    /// Readiness of every provider; asked each time, so logging in while the app
    /// runs unlocks a provider without a restart. Swappable in tests.
    pub providers: Arc<dyn Fn() -> Vec<ProviderStatus> + Send + Sync>,
    /// Opens a login command for the user (a terminal window). Swappable in tests.
    pub launch: Arc<Launcher>,
    /// Where user preferences are stored.
    pub settings: Arc<SettingsStore>,
    /// Gathers the machine state for the first-run check; swappable in tests.
    pub probe: Arc<dyn Fn() -> Probe + Send + Sync>,
    /// The local Odoo databases the user manages; swappable in tests.
    pub odoo: Arc<OdooRuntime>,
    /// The first-run setup: checks, installs and downloads.
    pub setup: Arc<crate::setup::SetupState>,
    /// The last check of the assistants and when: checking runs their CLIs (over a
    /// second with agy), too slow to repeat for every message.
    assistants_seen: Mutex<Option<(std::time::Instant, Vec<ProviderStatus>)>>,
}

/// How long a check of the assistants is reused for a message.
const ASSISTANTS_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

impl AppState {
    pub fn new(
        workspace: Workspace,
        claude: Option<ClaudeConfig>,
        settings: SettingsStore,
    ) -> Self {
        Self {
            workspace: Arc::new(workspace),
            claude,
            running: Mutex::default(),
            providers: Arc::new(crate::environment::provider_status),
            launch: Arc::new(crate::environment::open_in_terminal),
            settings: Arc::new(settings),
            probe: Arc::new(crate::environment::probe),
            odoo: Arc::new(OdooRuntime::for_app(
                OdooRuntime::default_root(),
                Tools::default(),
            )),
            setup: Arc::default(),
            assistants_seen: Mutex::default(),
        }
    }

    /// Check the assistants now, and remember the answer.
    pub fn check_assistants(&self) -> Vec<ProviderStatus> {
        let statuses = (self.providers)();
        *self.assistants_seen.lock().unwrap() = Some((std::time::Instant::now(), statuses.clone()));
        statuses
    }

    /// The assistants as last seen, when that was recent; else checked now.
    fn recent_assistants(&self) -> Vec<ProviderStatus> {
        match &*self.assistants_seen.lock().unwrap() {
            Some((at, statuses)) if at.elapsed() < ASSISTANTS_FRESH => return statuses.clone(),
            _ => {}
        }
        self.check_assistants()
    }

    /// Use another runtime folder and tools (tests).
    pub fn with_odoo(mut self, runtime: OdooRuntime) -> Self {
        self.odoo = Arc::new(runtime);
        self
    }

    /// Replace how the setup reaches the machine (tests).
    pub fn with_setup(mut self, hooks: crate::setup::SetupHooks) -> Self {
        self.setup = Arc::new(crate::setup::SetupState::new(hooks));
        self
    }

    /// Replace how provider readiness is checked (tests).
    pub fn with_providers(
        mut self,
        status: impl Fn() -> Vec<ProviderStatus> + Send + Sync + 'static,
    ) -> Self {
        self.providers = Arc::new(status);
        self
    }

    /// Replace how login commands are opened (tests record them instead).
    pub fn with_launcher(
        mut self,
        launch: impl Fn(&[String]) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        self.launch = Arc::new(launch);
        self
    }

    /// Replace the environment probe (tests use a fixed machine state).
    pub fn with_probe(mut self, probe: impl Fn() -> Probe + Send + Sync + 'static) -> Self {
        self.probe = Arc::new(probe);
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct ChatEventPayload {
    pub session_id: String,
    pub event: ChatEvent,
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct SessionData {
    pub meta: SessionMeta,
    /// The `.excalidraw` JSON, as stored.
    pub scene: String,
    pub transcript: Vec<TranscriptEntry>,
}

type CmdResult<T> = Result<T, String>;

fn user_error(e: anyhow::Error) -> String {
    e.to_string()
}

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> CmdResult<Vec<ProjectInfo>> {
    state.workspace.list().map_err(user_error)
}

#[tauri::command]
pub fn create_project(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    state.workspace.create_project(&name).map_err(user_error)
}

#[tauri::command]
pub fn create_session(
    state: State<'_, AppState>,
    project: String,
    title: String,
) -> CmdResult<SessionMeta> {
    state
        .workspace
        .create_session(&project, &title, "claude")
        .map_err(user_error)
}

/// Put a session in another project ("" = none). Its files stay where they are.
#[tauri::command]
pub fn move_session(
    state: State<'_, AppState>,
    session_id: String,
    project: String,
) -> CmdResult<()> {
    state
        .workspace
        .move_session(&session_id, &project)
        .map_err(user_error)
}

/// Pin a session at the top of the sidebar, or unpin it.
#[tauri::command]
pub fn pin_session(state: State<'_, AppState>, session_id: String, pinned: bool) -> CmdResult<()> {
    state
        .workspace
        .pin_session(&session_id, pinned)
        .map_err(user_error)
}

/// Pin a project at the top of the sidebar, or unpin it.
#[tauri::command]
pub fn pin_project(state: State<'_, AppState>, project: String, pinned: bool) -> CmdResult<()> {
    state
        .workspace
        .pin_project(&project, pinned)
        .map_err(user_error)
}

/// What every session of a project reads: instructions, files, the client's modules.
#[tauri::command]
pub fn project_context(
    state: State<'_, AppState>,
    project: String,
) -> CmdResult<specs_core::project_context::ProjectContext> {
    specs_core::project_context::read(&state.workspace, &project).map_err(user_error)
}

#[tauri::command]
pub fn set_project_instructions(
    state: State<'_, AppState>,
    project: String,
    text: String,
) -> CmdResult<()> {
    specs_core::project_context::set_instructions(&state.workspace, &project, &text)
        .map_err(user_error)
}

#[tauri::command]
pub async fn add_project_file(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<specs_core::project_context::ContextFile> {
    let ws = state.workspace.clone();
    tauri::async_runtime::spawn_blocking(move || {
        specs_core::project_context::add_file(&ws, &project, &path)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(user_error)
}

#[tauri::command]
pub fn remove_project_file(
    state: State<'_, AppState>,
    project: String,
    name: String,
) -> CmdResult<()> {
    specs_core::project_context::remove_file(&state.workspace, &project, &name).map_err(user_error)
}

/// Add the client's custom modules from a folder, without customer records.
#[tauri::command]
pub async fn import_project_modules(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<Vec<specs_core::project_context::ContextModule>> {
    let ws = state.workspace.clone();
    tauri::async_runtime::spawn_blocking(move || {
        specs_core::project_context::import_modules(&ws, &project, &path)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(user_error)
}

/// Import the client's Studio export; it replaces the previous one.
#[tauri::command]
pub async fn import_project_studio(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<Vec<specs_core::project_context::ContextModule>> {
    let ws = state.workspace.clone();
    tauri::async_runtime::spawn_blocking(move || {
        specs_core::project_context::import_studio(&ws, &project, &path)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(user_error)
}

/// Remove one line of the project's memory (the assistant writes it).
#[tauri::command]
pub fn forget_project_memory(
    state: State<'_, AppState>,
    project: String,
    line: String,
) -> CmdResult<()> {
    specs_core::project_context::forget_memory(&state.workspace, &project, &line)
        .map_err(user_error)
}

#[tauri::command]
pub fn link_project_database(
    state: State<'_, AppState>,
    project: String,
    database: String,
) -> CmdResult<()> {
    specs_core::project_context::link_database(&state.workspace, &project, &database)
        .map_err(user_error)
}

#[tauri::command]
pub fn unlink_project_database(
    state: State<'_, AppState>,
    project: String,
    database: String,
) -> CmdResult<()> {
    specs_core::project_context::unlink_database(&state.workspace, &project, &database)
        .map_err(user_error)
}

/// Link a folder of the client's modules (an Odoo.sh repository).
#[tauri::command]
pub fn add_project_module_folder(
    state: State<'_, AppState>,
    project: String,
    path: std::path::PathBuf,
) -> CmdResult<specs_core::project_context::ModuleFolder> {
    specs_core::project_context::add_module_folder(&state.workspace, &project, &path)
        .map_err(user_error)
}

#[tauri::command]
pub fn remove_project_module_folder(
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> CmdResult<()> {
    specs_core::project_context::remove_module_folder(&state.workspace, &project, &path)
        .map_err(user_error)
}

#[tauri::command]
pub fn leave_out_project_module(
    state: State<'_, AppState>,
    project: String,
    path: String,
    module: String,
) -> CmdResult<()> {
    specs_core::project_context::leave_out_module(&state.workspace, &project, &path, &module)
        .map_err(user_error)
}

/// Install the project's modules into each of its databases (can take minutes).
#[tauri::command]
pub async fn install_project_modules(state: State<'_, AppState>, project: String) -> CmdResult<()> {
    let ws = state.workspace.clone();
    with_odoo(&state, move |o| {
        specs_core::project_context::install(&ws, &project, o)
    })
    .await
}

/// A project's page: every session's drawing and every file.
#[tauri::command]
pub async fn project_overview(
    state: State<'_, AppState>,
    project: String,
) -> CmdResult<specs_core::project_context::ProjectOverview> {
    let ws = state.workspace.clone();
    tauri::async_runtime::spawn_blocking(move || {
        specs_core::project_context::overview(&ws, &project)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(user_error)
}

/// A project's file, or a session's (`session_id`), for the viewer.
#[tauri::command]
pub fn open_project_file(
    state: State<'_, AppState>,
    project: String,
    session_id: Option<String>,
    name: String,
) -> CmdResult<specs_core::project_context::FileContent> {
    specs_core::project_context::open_file(&state.workspace, &project, session_id.as_deref(), &name)
        .map_err(user_error)
}

#[tauri::command]
pub fn remove_project_module(
    state: State<'_, AppState>,
    project: String,
    name: String,
) -> CmdResult<()> {
    specs_core::project_context::remove_module(&state.workspace, &project, &name)
        .map_err(user_error)
}

#[tauri::command]
pub fn rename_session(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    title: String,
) -> CmdResult<SessionMeta> {
    state
        .workspace
        .rename_session(&project, &session_id, &title)
        .map_err(user_error)
}

#[tauri::command]
pub fn delete_session(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
) -> CmdResult<()> {
    if state.running.lock().unwrap().contains_key(&session_id) {
        return Err("Stop the assistant before deleting this session.".into());
    }
    state
        .workspace
        .delete_session(&project, &session_id)
        .map_err(user_error)
}

#[tauri::command]
pub fn delete_project(state: State<'_, AppState>, project: String) -> CmdResult<()> {
    let projects = state.workspace.list().map_err(user_error)?;
    let sessions = projects
        .iter()
        .find(|p| p.name == project)
        .map(|p| p.sessions.as_slice())
        .unwrap_or_default();
    let busy = {
        let running = state.running.lock().unwrap();
        sessions.iter().any(|s| running.contains_key(&s.id))
    };
    if busy {
        return Err("Stop the assistant before deleting this project.".into());
    }
    state.workspace.delete_project(&project).map_err(user_error)
}

#[tauri::command]
pub fn load_session(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
) -> CmdResult<SessionData> {
    let ws = &state.workspace;
    Ok(SessionData {
        meta: ws.session(&project, &session_id).map_err(user_error)?,
        scene: ws.read_scene(&project, &session_id).map_err(user_error)?,
        transcript: ws
            .read_transcript(&project, &session_id)
            .map_err(user_error)?,
    })
}

#[tauri::command]
pub fn load_scene(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
) -> CmdResult<String> {
    state
        .workspace
        .read_scene(&project, &session_id)
        .map_err(user_error)
}

#[tauri::command]
pub fn save_scene(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    scene: String,
) -> CmdResult<()> {
    state
        .workspace
        .write_scene(&project, &session_id, &scene)
        .map_err(user_error)
}

/// Start a turn in the background. Progress arrives as [`CHAT_EVENT`] events,
/// always ending with a `finished` event.
/// Async so the window never waits: on Linux a plain command runs on the thread
/// that draws the window.
#[tauri::command]
// Each argument is one named field of the UI's call; grouping them would only move
// the same list into a struct.
#[allow(clippy::too_many_arguments)]
pub async fn send_message<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    text: String,
    model: Option<String>,
    effort: Option<String>,
    attachments: Option<Vec<specs_core::attachments::Attachment>>,
) -> CmdResult<()> {
    // The AI is told where the attached reports' text and layout are.
    let text = match attachments.as_deref() {
        Some(list) if !list.is_empty() => {
            format!("{text}\n\n{}", specs_core::attachments::mention(list))
        }
        _ => text,
    };
    let Some(base) = &state.claude else {
        return Err("The assistant is not set up.".into());
    };
    let meta = state
        .workspace
        .session(&project, &session_id)
        .map_err(user_error)?;
    let settings = state.settings.load();
    let prepare = |assistants: &[ProviderStatus]| {
        specs_core::turn::prepare_turn(
            base,
            &settings,
            assistants,
            specs_core::turn::TurnRequest {
                session: &meta,
                text: &text,
                model: model.clone(),
                effort: effort.clone(),
            },
        )
    };
    // A recent check is enough when the assistant was ready; if not, check again:
    // the person may have just logged in.
    let turn = match prepare(&state.recent_assistants()) {
        Ok(turn) => turn,
        Err(_) => prepare(&state.check_assistants()).map_err(user_error)?,
    };
    if let Some(provider) = turn.new_provider {
        state
            .workspace
            .set_provider(&project, &session_id, provider.id())
            .map_err(user_error)?;
    }
    let claude = turn.config;
    let (cancel_tx, cancel_rx) = oneshot::channel();
    {
        let mut running = state.running.lock().unwrap();
        if running.contains_key(&session_id) {
            return Err("The assistant is still answering in this session.".into());
        }
        running.insert(session_id.clone(), Some(cancel_tx));
    }

    let workspace = state.workspace.clone();
    tauri::async_runtime::spawn(async move {
        let emit = |event: ChatEvent| {
            let payload = ChatEventPayload {
                session_id: session_id.clone(),
                event,
            };
            let _ = app.emit(CHAT_EVENT, payload);
        };
        let result = chat::send_message(
            &workspace,
            &project,
            &session_id,
            &text,
            &claude,
            emit,
            cancel_rx,
        )
        .await;
        // Free the session before announcing the end, so the UI can send right away.
        app.state::<AppState>()
            .running
            .lock()
            .unwrap()
            .remove(&session_id);
        let last = result.unwrap_or_else(|e| ChatEvent::Finished {
            is_error: true,
            message: Some(e.to_string()),
        });
        emit(last);
    });
    Ok(())
}

/// Attach a file (a PDF report) to the session: its text, with personal data
/// removed, and a small layout picture are kept for the AI; the file itself is not.
#[tauri::command]
pub async fn attach_file(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    path: std::path::PathBuf,
) -> CmdResult<specs_core::attachments::Attachment> {
    let dir = state
        .workspace
        .session_dir(&project, &session_id)
        .map_err(user_error)?;
    tauri::async_runtime::spawn_blocking(move || {
        specs_core::attachments::attach_pdf(&dir, &path, &Default::default())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(user_error)
}

/// Sessions matching a search, by title and by what was said in them (Ctrl+K).
#[tauri::command]
pub async fn search_sessions(
    state: State<'_, AppState>,
    query: String,
) -> CmdResult<Vec<specs_core::search::SearchHit>> {
    let workspace = state.workspace.clone();
    tauri::async_runtime::spawn_blocking(move || specs_core::search::search(&workspace, &query, 30))
        .await
        .map_err(|e| e.to_string())?
        .map_err(user_error)
}

/// Sessions whose assistant is answering right now, so the UI can offer Stop when
/// it opens one of them (also after the UI reloaded).
#[tauri::command]
pub fn running_sessions(state: State<'_, AppState>) -> Vec<String> {
    let mut ids: Vec<String> = state.running.lock().unwrap().keys().cloned().collect();
    ids.sort();
    ids
}

#[tauri::command]
pub fn cancel_turn(state: State<'_, AppState>, session_id: String) {
    if let Some(cancel) = state
        .running
        .lock()
        .unwrap()
        .get_mut(&session_id)
        .and_then(Option::take)
    {
        let _ = cancel.send(());
    }
}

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

/// The models of every provider, for the chat's model picker. A provider that is not
/// ready (not installed, not logged in) is listed with its models locked.
#[tauri::command]
pub async fn list_models(state: State<'_, AppState>) -> CmdResult<Vec<models::Model>> {
    let statuses = provider_statuses(&state).await?;
    Ok(models::all_models(|provider| {
        statuses.iter().any(|s| s.provider == provider && s.ready())
    }))
}

/// Whether each provider is installed and logged in (Settings and the model menu).
#[tauri::command]
pub async fn provider_status(state: State<'_, AppState>) -> CmdResult<Vec<ProviderStatus>> {
    provider_statuses(&state).await
}

/// Checking runs the CLIs (up to a second or two), so keep it off the UI thread.
async fn provider_statuses(state: &AppState) -> CmdResult<Vec<ProviderStatus>> {
    let check = state.providers.clone();
    let statuses = tauri::async_runtime::spawn_blocking(move || check())
        .await
        .map_err(|e| e.to_string())?;
    *state.assistants_seen.lock().unwrap() = Some((std::time::Instant::now(), statuses.clone()));
    Ok(statuses)
}

/// Open the provider's login in a terminal window. The UI re-checks the status
/// when the user comes back to the app.
#[tauri::command]
pub async fn login_provider(state: State<'_, AppState>, provider: Provider) -> CmdResult<()> {
    let statuses = provider_statuses(&state).await?;
    let status = statuses
        .iter()
        .find(|s| s.provider == provider)
        .ok_or("Unknown assistant.")?;
    let program = status
        .program
        .as_ref()
        .ok_or_else(|| format!("{} is not installed on this computer.", status.name))?;
    (state.launch)(&providers::login_command(provider, program))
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

// --- Local Odoo databases ---------------------------------------------------------

/// Run a database action off the UI thread; creating one can take minutes.
async fn with_odoo<T: Send + 'static>(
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

/// What the "New database" form starts with for a version.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct DatabaseForm {
    /// The next free name, e.g. "db-19-3".
    pub suggested_label: String,
    /// This computer has the enterprise source for the version.
    pub enterprise_available: bool,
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

/// Set where the client's Odoo runs for this session ("online" or "sh").
#[tauri::command]
pub fn set_session_hosting(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    hosting: Option<String>,
) -> CmdResult<()> {
    state
        .workspace
        .set_hosting(&project, &session_id, hosting.as_deref())
        .map(|_| ())
        .map_err(user_error)
}

/// Set the client's Odoo version for this session (e.g. "19.0", "saas-19.2").
#[tauri::command]
pub fn set_session_version(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    version: Option<String>,
) -> CmdResult<()> {
    state
        .workspace
        .set_version(&project, &session_id, version.as_deref())
        .map(|_| ())
        .map_err(user_error)
}

/// Choose the database a session's screenshots use (`None` = Auto).
#[tauri::command]
pub fn set_session_database(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    database: Option<String>,
) -> CmdResult<()> {
    if state.running.lock().unwrap().contains_key(&session_id) {
        return Err("Wait until the assistant has finished to change the database.".into());
    }
    state
        .workspace
        .set_database(&project, &session_id, database.as_deref())
        .map_err(user_error)
}

/// Register state and every command on a builder (shared by the app and tests).
pub fn register<R: Runtime>(builder: tauri::Builder<R>, state: AppState) -> tauri::Builder<R> {
    builder
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            list_projects,
            create_project,
            create_session,
            rename_session,
            delete_session,
            delete_project,
            move_session,
            pin_session,
            pin_project,
            project_context,
            import_project_studio,
            forget_project_memory,
            link_project_database,
            unlink_project_database,
            add_project_module_folder,
            remove_project_module_folder,
            leave_out_project_module,
            install_project_modules,
            set_project_instructions,
            add_project_file,
            remove_project_file,
            import_project_modules,
            remove_project_module,
            project_overview,
            open_project_file,
            load_session,
            load_scene,
            save_scene,
            send_message,
            attach_file,
            search_sessions,
            cancel_turn,
            running_sessions,
            write_file,
            get_settings,
            save_settings,
            check_environment,
            list_models,
            provider_status,
            login_provider,
            list_databases,
            database_form,
            create_database,
            rename_database,
            duplicate_database,
            reset_database,
            delete_database,
            start_database,
            stop_database,
            set_session_database,
            set_session_hosting,
            set_session_version,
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
