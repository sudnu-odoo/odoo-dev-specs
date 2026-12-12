//! The first-run setup: what is missing on this computer, installing it with one
//! password prompt, downloading the Odoo source in the background (progress sent as
//! events), signing in to GitHub for Enterprise, and using folders people already have.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use odoo_runtime::runtime::{
    BrokenSource, Edition, FoundSource, NoAccess, Runtime as OdooRuntime, SourceState, VersionInfo,
};
use odoo_runtime::support::{AssistantLine, SupportReport};
use odoo_runtime::system::{self, SystemProbe, SystemReport};
use odoo_runtime::version::latest_saas;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime, State};

use crate::commands::{blocking, user_error, AppState};
use specs_core::providers::ProviderStatus;

mod tasks;
use tasks::TaskRegistry;
pub use tasks::{Task, TaskState};

const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);

/// Name of the event carrying a [`TaskUpdate`] to the UI.
pub const SETUP_EVENT: &str = "setup-progress";

/// Runs the fix script as root; returns its output, or a sentence for the user.
pub type Elevate = dyn Fn(&str) -> Result<String, String> + Send + Sync;

/// Is GitHub's tool there, and can the app's key read Odoo's repositories?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GithubStatus {
    pub installed: bool,
    /// The app's key reads Odoo Community (any GitHub account can).
    pub connected: bool,
    /// It also reads Odoo Enterprise (the account has access).
    pub enterprise: bool,
    /// GitHub did not answer (offline, or blocked by the network).
    pub unreachable: bool,
}

/// Opens a command for the user to follow (a login), or says why it could not.
pub type Launcher = dyn Fn(&[String]) -> Result<(), String> + Send + Sync;

/// Everything the app learns from or does to the computer outside its own
/// folders, in one place so tests can stand in for the real machine.
pub struct MachineHooks {
    /// The system's programs (PostgreSQL, Python, Git, Chrome…).
    pub system: Arc<dyn Fn() -> SystemProbe + Send + Sync>,
    /// Is each AI assistant installed and logged in? Runs their CLIs.
    pub assistants: Arc<dyn Fn() -> Vec<ProviderStatus> + Send + Sync>,
    pub launch: Arc<Launcher>,
    pub elevate: Arc<Elevate>,
    pub github: Arc<dyn Fn(&OdooRuntime) -> GithubStatus + Send + Sync>,
    /// The person's Linux user name, for their database user.
    pub user: String,
    /// Their home folder, where Odoo checkouts are looked for (e.g. odev's worktrees).
    pub home: PathBuf,
}

impl Default for MachineHooks {
    fn default() -> Self {
        Self {
            system: Arc::new(system::probe),
            assistants: Arc::new(crate::environment::provider_status),
            launch: Arc::new(crate::environment::open_in_terminal),
            elevate: Arc::new(system::run_as_root),
            github: Arc::new(github_status),
            user: std::env::var("USER").unwrap_or_default(),
            home: dirs::home_dir().unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskUpdate {
    pub key: String,
    pub task: Task,
}

/// The setup's long steps of this run of the app.
#[derive(Default)]
pub struct SetupState {
    tasks: TaskRegistry,
}

/// Everything the setup screen shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct SetupStatus {
    pub system: SystemReport,
    /// Odoo versions ready to use (their source is on this computer), newest first.
    pub versions: Vec<String>,
    /// The versions in use, with where their files are.
    pub sources: Vec<VersionInfo>,
    /// Folders in use that were moved or deleted since.
    pub broken: Vec<BrokenSource>,
    /// Odoo source found on the computer that is not used yet.
    pub found: Vec<FoundSource>,
    /// At least one AI assistant is installed and logged in.
    pub ai_ready: bool,
    /// Long steps still going or finished in this run of the app.
    pub tasks: HashMap<String, Task>,
}

/// A long step, as the UI knows it: "tools", "community:19.0", "python:19.0"…
enum TaskKey {
    /// Installing or repairing the system's tools (PostgreSQL…).
    Tools,
    Download(Edition, String),
    Python(String),
}

impl std::fmt::Display for TaskKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TaskKey::Tools => f.write_str("tools"),
            TaskKey::Download(Edition::Community, version) => write!(f, "community:{version}"),
            TaskKey::Download(Edition::Enterprise, version) => write!(f, "enterprise:{version}"),
            TaskKey::Python(version) => write!(f, "python:{version}"),
        }
    }
}

/// Record a task's state and tell the UI.
fn update<R: Runtime>(app: &AppHandle<R>, setup: &SetupState, key: &TaskKey, task: Task) {
    let key = &key.to_string();
    setup.tasks.update(key, task.clone());
    emit_task(app, key, task);
}

fn start_task<R: Runtime>(
    app: &AppHandle<R>,
    setup: &SetupState,
    key: &TaskKey,
    task: Task,
) -> bool {
    let key = &key.to_string();
    if !setup.tasks.start(key, task.clone()) {
        return false;
    }
    emit_task(app, key, task);
    true
}

fn emit_task<R: Runtime>(app: &AppHandle<R>, key: &str, task: Task) {
    let _ = app.emit(
        SETUP_EVENT,
        TaskUpdate {
            key: key.to_string(),
            task,
        },
    );
}

fn running(progress: Option<u8>, message: &str) -> Task {
    Task {
        state: TaskState::Running,
        progress,
        message: message.into(),
    }
}

fn finished(state: TaskState, message: impl Into<String>) -> Task {
    Task {
        state,
        progress: None,
        message: message.into(),
    }
}

#[tauri::command]
pub async fn setup_status(state: State<'_, AppState>) -> Result<SetupStatus, String> {
    let (setup, odoo, machine) = (
        state.setup.clone(),
        state.odoo.clone(),
        state.machine.clone(),
    );
    blocking(move || {
        let sources: Vec<VersionInfo> = odoo
            .downloaded_versions()
            .into_iter()
            .filter(|v| v.community != SourceState::Missing)
            .collect();
        let versions = sources.iter().map(|v| v.version.clone()).collect();
        let found = odoo.unused_sources(&machine.home);
        SetupStatus {
            system: system::report(&(machine.system)()),
            versions,
            sources,
            broken: odoo.broken_sources(),
            found,
            ai_ready: (machine.assistants)().iter().any(|p| p.ready()),
            tasks: setup.tasks.snapshot(),
        }
    })
    .await
}

/// Use the Odoo source found on the computer where it is: nothing is downloaded and
/// the folders are never changed. Returns the versions newly available.
#[tauri::command]
pub async fn use_found_sources(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let (odoo, home) = (state.odoo.clone(), state.machine.home.clone());
    blocking(move || odoo.use_found_sources(&home))
        .await?
        .map_err(user_error)
}

/// Use a folder the person picked (an odev worktree folder, or an `odoo` checkout):
/// its version is read from the code. Returns that version.
#[tauri::command]
pub async fn use_source_folder(
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<String, String> {
    let odoo = state.odoo.clone();
    blocking(move || odoo.use_source_at(&path))
        .await?
        .map_err(user_error)
}

/// Whether the app's key reads Odoo's repositories (for downloading, in Settings).
#[tauri::command]
pub async fn github_status_cmd(state: State<'_, AppState>) -> Result<GithubStatus, String> {
    let (machine, odoo) = (state.machine.clone(), state.odoo.clone());
    blocking(move || (machine.github)(&odoo)).await
}

/// Install and start whatever the computer is missing, with one password prompt.
/// Resolves when done; progress also arrives as "tools" task events.
#[tauri::command]
pub async fn install_tools<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    run_tools_task(
        &app,
        &state,
        "Installing… (type your password in the window)",
        "Everything is installed.",
        |probe| {
            let fixes = system::plan(&probe());
            (!fixes.is_empty()).then_some(fixes)
        },
    )
    .await
}

/// Reinstall PostgreSQL's programs and set it up again, when the usual fixes did not
/// cure it. Its databases are kept. Progress arrives as the "tools" task.
#[tauri::command]
pub async fn repair_postgres<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    run_tools_task(
        &app,
        &state,
        "Repairing PostgreSQL… (type your password in the window)",
        "PostgreSQL is repaired.",
        |_| Some(system::repair_fixes()),
    )
    .await
}

/// The "tools" task: run the fixes `choose` picks, given the machine's probe (none:
/// nothing to do), with one password prompt, then check the machine again.
async fn run_tools_task<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    running_message: &str,
    done_message: &str,
    choose: impl FnOnce(&dyn Fn() -> SystemProbe) -> Option<Vec<system::Fix>> + Send + 'static,
) -> Result<(), String> {
    let setup = state.setup.clone();
    let user = state.machine.user.clone();
    if !system::valid_user(&user) {
        return Err(format!("Cannot set up a database user for \"{user}\"."));
    }
    if !start_task(app, &setup, &TaskKey::Tools, running(None, running_message)) {
        return Err("The tools are already being installed.".into());
    }
    let machine = state.machine.clone();
    let result = blocking(move || {
        let Some(fixes) = choose(&*machine.system) else {
            return Ok(());
        };
        system::apply_and_verify(
            &system::script(&fixes, &user),
            |script| (machine.elevate)(script),
            || (machine.system)(),
        )
    })
    .await
    .and_then(|r| r);
    let task = match &result {
        Ok(()) => finished(TaskState::Done, done_message),
        Err(e) => finished(TaskState::Failed, e.clone()),
    };
    update(app, &setup, &TaskKey::Tools, task);
    result
}

/// Stop using a folder for a version (e.g. one that was moved); its files stay.
#[tauri::command]
pub async fn forget_source(
    state: State<'_, AppState>,
    version: String,
    edition: Edition,
) -> Result<(), String> {
    let odoo = state.odoo.clone();
    blocking(move || odoo.forget_source(&version, edition))
        .await?
        .map_err(user_error)
}

/// Install a version's Python packages now, in the background (task "python:<version>").
#[tauri::command]
pub async fn prepare_odoo<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    version: String,
) -> Result<(), String> {
    let (odoo, v) = (state.odoo.clone(), version.clone());
    if blocking(move || odoo.source_state(&v, Edition::Community)).await? == SourceState::Missing {
        return Err(format!("Odoo {version} is not on this computer."));
    }
    let key = TaskKey::Python(version.clone());
    let setup = state.setup.clone();
    if !start_task(
        &app,
        &setup,
        &key,
        running(None, "Installing Odoo's Python packages… (a few minutes)"),
    ) {
        return Ok(());
    }
    let odoo = state.odoo.clone();
    std::thread::spawn(move || {
        let task = match odoo.ensure_venv(&version) {
            Ok(_) => finished(TaskState::Done, "Ready."),
            // The last line says what failed (e.g. one package that did not build).
            Err(e) => finished(
                TaskState::Failed,
                format!("{e:#}")
                    .lines()
                    .last()
                    .unwrap_or_default()
                    .to_string(),
            ),
        };
        update(&app, &setup, &key, task);
    });
    Ok(())
}

/// A plain-text report of every check, to paste to whoever helps: personal paths
/// and the user name are hidden.
#[tauri::command]
pub async fn setup_report(state: State<'_, AppState>) -> Result<String, String> {
    let (setup, odoo, machine) = (
        state.setup.clone(),
        state.odoo.clone(),
        state.machine.clone(),
    );
    blocking(move || {
        let assistants: Vec<AssistantLine> = (machine.assistants)()
            .into_iter()
            .map(|p| AssistantLine {
                name: p.name,
                installed: p.installed,
                logged_in: p.logged_in,
            })
            .collect();
        let failed_steps: Vec<(String, String)> = setup
            .tasks
            .snapshot()
            .into_iter()
            .filter(|(_, t)| t.state == TaskState::Failed)
            .map(|(k, t)| (k, t.message))
            .collect();
        SupportReport {
            app_version: env!("CARGO_PKG_VERSION"),
            system: &system::report(&(machine.system)()),
            versions: &odoo.downloaded_versions(),
            broken: &odoo.broken_sources(),
            assistants: &assistants,
            failed_steps: &failed_steps,
            home: &machine.home,
            user: &machine.user,
        }
        .render()
    })
    .await
}

/// Start downloading a version's Community or Enterprise source in the background.
/// After Community, Odoo's Python packages are prepared too, so the first spec is fast.
#[tauri::command]
pub fn download_odoo<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    version: String,
    edition: Edition,
) -> Result<(), String> {
    let key = TaskKey::Download(edition, version.clone());
    let setup = state.setup.clone();
    if !start_task(&app, &setup, &key, running(Some(0), "Downloading…")) {
        return Ok(());
    }
    let odoo = state.odoo.clone();
    std::thread::spawn(move || {
        let outcome = odoo.download_and_prepare(&version, edition, &mut |progress| {
            let message = match progress {
                Some(_) => "Downloading…",
                None => "Preparing Odoo… (a few minutes)",
            };
            update(&app, &setup, &key, running(progress, message));
        });
        let task = match outcome {
            Ok(()) => finished(TaskState::Done, "Ready."),
            Err(e) if e.is::<NoAccess>() => finished(TaskState::NoAccess, e.to_string()),
            Err(e) => finished(TaskState::Failed, user_error(e)),
        };
        update(&app, &setup, &key, task);
    });
    Ok(())
}

/// Connect GitHub: make the app's own SSH key, then one browser sign-in (in a
/// terminal window) that allows adding keys and adds it to the person's account.
#[tauri::command]
pub async fn github_connect(state: State<'_, AppState>) -> Result<(), String> {
    let odoo = state.odoo.clone();
    blocking(move || odoo.ensure_ssh_key())
        .await?
        .map_err(user_error)?;
    (state.machine.launch)(&state.odoo.github_connect_command())
}

/// The Odoo versions on this computer, and where downloads go. Local only, so it
/// answers at once; the versions Odoo publishes come from `odoo_published_versions`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct OdooVersions {
    pub downloaded: Vec<VersionInfo>,
    /// The folder downloads go to, e.g. ~/odoo-versions (one folder per version).
    pub downloads_folder: String,
}

#[tauri::command]
pub async fn odoo_versions(state: State<'_, AppState>) -> Result<OdooVersions, String> {
    let odoo = state.odoo.clone();
    blocking(move || OdooVersions {
        downloaded: odoo.downloaded_versions(),
        downloads_folder: odoo.downloads_dir().display().to_string(),
    })
    .await
}

/// The versions Odoo publishes on GitHub (may take a few seconds, or fail offline).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct PublishedVersions {
    pub available: Vec<String>,
    pub latest_saas: Option<String>,
}

#[tauri::command]
pub async fn odoo_published_versions(
    state: State<'_, AppState>,
) -> Result<PublishedVersions, String> {
    let odoo = state.odoo.clone();
    blocking(move || {
        let available = odoo.available_versions().map_err(user_error)?;
        Ok(PublishedVersions {
            latest_saas: latest_saas(&available).cloned(),
            available,
        })
    })
    .await?
}

#[tauri::command]
pub async fn remove_odoo_version(
    state: State<'_, AppState>,
    version: String,
) -> Result<(), String> {
    let odoo = state.odoo.clone();
    blocking(move || odoo.remove_version(&version))
        .await?
        .map_err(user_error)
}

/// Update a version's source now (the weekly update, on demand).
#[tauri::command]
pub async fn update_odoo_version(
    state: State<'_, AppState>,
    version: String,
) -> Result<(), String> {
    let odoo = state.odoo.clone();
    blocking(move || odoo.update_if_stale(&version, Duration::ZERO))
        .await?
        .map(|_| ())
        .map_err(user_error)
}

/// At start, record the databases older app versions left, then quietly bring
/// each version older than a week up to date.
pub fn start_upkeep(odoo: Arc<OdooRuntime>) {
    std::thread::spawn(move || {
        if let Err(e) = odoo.adopt_unknown_databases() {
            eprintln!("could not record the existing databases: {e:#}");
        }
        for (version, e) in odoo.update_stale_versions(WEEK) {
            eprintln!("could not update Odoo {version}: {e:#}");
        }
    });
}

/// Use a folder the person already has for a version's Community or Enterprise.
#[tauri::command]
pub async fn use_odoo_folder(
    state: State<'_, AppState>,
    version: String,
    edition: Edition,
    path: PathBuf,
) -> Result<(), String> {
    let odoo = state.odoo.clone();
    blocking(move || odoo.use_folder(&version, edition, &path))
        .await?
        .map_err(user_error)
}

// --- The real machine --------------------------------------------------------------

fn github_status(odoo: &OdooRuntime) -> GithubStatus {
    let installed = specs_core::locate::locate("gh").is_some();
    // Without the app's key there is nothing to test yet.
    let access = if odoo.ssh_key_path().is_file() {
        odoo.github_access()
    } else {
        Default::default()
    };
    GithubStatus {
        installed,
        connected: access.community,
        enterprise: access.enterprise,
        unreachable: access.unreachable,
    }
}
