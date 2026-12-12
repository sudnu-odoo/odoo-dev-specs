//! The first-run setup: what is missing on this computer, installing it with one
//! password prompt, downloading the Odoo source in the background (progress sent as
//! events), signing in to GitHub for Enterprise, and using folders people already have.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use odoo_runtime::runtime::{
    BrokenSource, Edition, FoundSource, NoAccess, Runtime as OdooRuntime, SourceState, VersionInfo,
};
use odoo_runtime::system::{self, SystemProbe, SystemReport};
use odoo_runtime::version::OdooVersion;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime, State};

use crate::commands::{blocking, user_error, AppState};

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

/// How the setup reaches the machine; swappable in tests.
pub struct SetupHooks {
    pub probe: Arc<dyn Fn() -> SystemProbe + Send + Sync>,
    pub elevate: Arc<Elevate>,
    pub github: Arc<dyn Fn(&OdooRuntime) -> GithubStatus + Send + Sync>,
    /// The person's Linux user name, for their database user.
    pub user: String,
    /// Their home folder, where Odoo checkouts are looked for (e.g. odev's worktrees).
    pub home: PathBuf,
}

impl Default for SetupHooks {
    fn default() -> Self {
        Self {
            probe: Arc::new(system::probe),
            elevate: Arc::new(run_as_root),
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

#[derive(Default)]
pub struct SetupState {
    pub hooks: SetupHooks,
    tasks: TaskRegistry,
}

impl SetupState {
    pub fn new(hooks: SetupHooks) -> Self {
        Self {
            hooks,
            tasks: TaskRegistry::default(),
        }
    }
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
    let (setup, odoo, providers) = (
        state.setup.clone(),
        state.odoo.clone(),
        state.providers.clone(),
    );
    blocking(move || {
        let sources: Vec<VersionInfo> = odoo
            .downloaded_versions()
            .into_iter()
            .filter(|v| v.community != SourceState::Missing)
            .collect();
        let versions = sources.iter().map(|v| v.version.clone()).collect();
        let found = odoo.unused_sources(&setup.hooks.home);
        SetupStatus {
            system: system::report(&(setup.hooks.probe)()),
            versions,
            sources,
            broken: odoo.broken_sources(),
            found,
            ai_ready: providers().iter().any(|p| p.ready()),
            tasks: setup.tasks.snapshot(),
        }
    })
    .await
}

/// Use the Odoo source found on the computer where it is: nothing is downloaded and
/// the folders are never changed. Returns the versions newly available.
#[tauri::command]
pub async fn use_found_sources(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let (odoo, home) = (state.odoo.clone(), state.setup.hooks.home.clone());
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
    let (setup, odoo) = (state.setup.clone(), state.odoo.clone());
    blocking(move || (setup.hooks.github)(&odoo)).await
}

/// Install and start whatever the computer is missing, with one password prompt.
/// Resolves when done; progress also arrives as "tools" task events.
#[tauri::command]
pub async fn install_tools<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let setup = state.setup.clone();
    let user = setup.hooks.user.clone();
    if !system::valid_user(&user) {
        return Err(format!("Cannot set up a database user for \"{user}\"."));
    }
    if !start_task(
        &app,
        &setup,
        &TaskKey::Tools,
        running(None, "Installing… (type your password in the window)"),
    ) {
        return Err("The tools are already being installed.".into());
    }
    let probe = setup.clone();
    let fixes = blocking(move || system::plan(&(probe.hooks.probe)())).await?;
    if fixes.is_empty() {
        update(
            &app,
            &setup,
            &TaskKey::Tools,
            finished(TaskState::Done, "Everything is installed."),
        );
        return Ok(());
    }
    let script = system::script(&fixes, &user);
    let result = blocking(move || {
        (setup.hooks.elevate)(&script).and_then(|_| {
            // Check again: the script ran, but only a working machine counts.
            let report = system::report(&(setup.hooks.probe)());
            match report.requirements.iter().find(|r| !r.ok) {
                None => Ok(()),
                Some(r) => Err(r.problem.clone()),
            }
        })
    })
    .await
    .and_then(|r| r);
    let setup = &state.setup;
    match result {
        Ok(()) => {
            update(
                &app,
                setup,
                &TaskKey::Tools,
                finished(TaskState::Done, "Everything is installed."),
            );
            Ok(())
        }
        Err(e) => {
            update(
                &app,
                setup,
                &TaskKey::Tools,
                finished(TaskState::Failed, e.clone()),
            );
            Err(e)
        }
    }
}

/// Reinstall PostgreSQL's programs and set it up again, when the usual fixes did not
/// cure it. Its databases are kept. Progress arrives as the "tools" task.
#[tauri::command]
pub async fn repair_postgres<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let setup = state.setup.clone();
    let user = setup.hooks.user.clone();
    if !system::valid_user(&user) {
        return Err(format!("Cannot set up a database user for \"{user}\"."));
    }
    if !start_task(
        &app,
        &setup,
        &TaskKey::Tools,
        running(
            None,
            "Repairing PostgreSQL… (type your password in the window)",
        ),
    ) {
        return Err("The tools are already being installed.".into());
    }
    let script = system::repair_script(&user);
    let check = setup.clone();
    let result = blocking(move || {
        (check.hooks.elevate)(&script).and_then(|_| {
            let report = system::report(&(check.hooks.probe)());
            match report.requirements.iter().find(|r| !r.ok) {
                None => Ok(()),
                Some(r) => Err(r.problem.clone()),
            }
        })
    })
    .await
    .and_then(|r| r);
    match result {
        Ok(()) => {
            update(
                &app,
                &setup,
                &TaskKey::Tools,
                finished(TaskState::Done, "PostgreSQL is repaired."),
            );
            Ok(())
        }
        Err(e) => {
            update(
                &app,
                &setup,
                &TaskKey::Tools,
                finished(TaskState::Failed, e.clone()),
            );
            Err(e)
        }
    }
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
    let (setup, odoo, providers) = (
        state.setup.clone(),
        state.odoo.clone(),
        state.providers.clone(),
    );
    blocking(move || {
        let mut lines = vec![
            format!("Odoo Dev Specs {}", env!("CARGO_PKG_VERSION")),
            String::new(),
            "Tools".into(),
        ];
        for r in system::report(&(setup.hooks.probe)()).requirements {
            lines.push(match r.cause {
                None => format!("  ok    {}", r.label),
                Some(cause) => format!("  FAIL  {}: {} ({cause:?})", r.label, r.problem),
            });
        }
        lines.push("Odoo source".into());
        let shown = |p: &Option<PathBuf>| {
            p.as_ref()
                .map_or_else(|| "-".to_string(), |p| p.display().to_string())
        };
        for v in odoo.downloaded_versions() {
            lines.push(format!(
                "  {}  community {}  enterprise {}  python {}",
                v.version,
                shown(&v.community_path),
                shown(&v.enterprise_path),
                if v.python_ready { "ready" } else { "not ready" }
            ));
        }
        for b in odoo.broken_sources() {
            lines.push(format!(
                "  MISSING {} {:?}: {}",
                b.version,
                b.edition,
                b.path.display()
            ));
        }
        lines.push("AI assistants".into());
        for p in providers() {
            let state = match (p.installed, p.logged_in) {
                (false, _) => "not installed",
                (true, false) => "not logged in",
                (true, true) => "ready",
            };
            lines.push(format!("  {}: {state}", p.name));
        }
        let failed: Vec<String> = setup
            .tasks
            .snapshot()
            .iter()
            .filter(|(_, t)| t.state == TaskState::Failed)
            .map(|(k, t)| format!("  {k}: {}", t.message))
            .collect();
        if !failed.is_empty() {
            lines.push("Failed steps".into());
            lines.extend(failed);
        }
        redact(&lines.join("\n"), &setup.hooks.home, &setup.hooks.user)
    })
    .await
}

/// Hide the home folder (shown as ~) and the user name.
fn redact(text: &str, home: &std::path::Path, user: &str) -> String {
    let home = home.display().to_string();
    let text = if home.len() > 1 {
        text.replace(&home, "~")
    } else {
        text.to_string()
    };
    // A short name ("ana") would also match inside ordinary words.
    if user.len() > 2 {
        text.replace(&format!("/{user}/"), "/<user>/")
            .replace(&format!("\"{user}\""), "\"<user>\"")
    } else {
        text
    }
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
    let public = state.odoo.ssh_key_path().with_extension("pub");
    // Already signed in: only ask for the extra permission; then add the key
    // ("already in use" just means it was added before).
    let script = r#"echo "GitHub shows a one-time code below (like ABCD-1234)."
echo "Type it on the GitHub page that opens (github.com/login/device)."
echo "It is not sent by email: it is only shown here."
echo
if gh auth status --hostname github.com >/dev/null 2>&1; then
  gh auth refresh --hostname github.com --scopes admin:public_key
else
  gh auth login --hostname github.com --web --scopes admin:public_key
fi
gh ssh-key add "$1" --title "Odoo Dev Specs ($(hostname))" 2>&1 | grep -v "already in use" || true"#;
    (state.launch)(&[
        "sh".into(),
        "-c".into(),
        script.into(),
        "sh".into(),
        public.display().to_string(),
    ])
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
            latest_saas: available
                .iter()
                .find(|v| v.parse::<OdooVersion>().is_ok_and(OdooVersion::is_saas))
                .cloned(),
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

/// Ubuntu's password window (`pkexec`) running the script as root.
fn run_as_root(script: &str) -> Result<String, String> {
    let out = Command::new("pkexec")
        .args(["/bin/bash", "-c", script])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| {
            "The password window (pkexec) is not available on this computer.".to_string()
        })?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    match out.status.code() {
        Some(0) => Ok(text),
        // pkexec: the window was closed or the password was wrong three times.
        Some(126) | Some(127) => {
            Err("The password was not given, so nothing was installed.".into())
        }
        _ => {
            let mut last: Vec<&str> = text.lines().rev().take(6).collect();
            last.reverse();
            Err(format!("Installing failed:\n{}", last.join("\n")))
        }
    }
}

fn github_status(odoo: &OdooRuntime) -> GithubStatus {
    let installed = std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join("gh").is_file()));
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
