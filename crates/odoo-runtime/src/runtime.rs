//! Fresh local Odoo databases for screenshots, run with `odoo-bin` directly.
//!
//! Everything lives in one runtime folder, independent of developer tools:
//!
//! ```text
//! <root>/sources/<version>/odoo   Odoo source (a worktree; also .../enterprise)
//! <root>/venvs/<version>          Python virtualenv with Odoo's requirements
//! <root>/data                     Odoo data dir (filestores)
//! <root>/state                    running servers and their logs
//! ```
//!
//! Databases are numbered per version (`specs_db_19_1`, shown as "db-19-1") and
//! reused by the sessions of that version; they never hold customer data. Only
//! `specs_*` databases are ever listed or deleted.
//! Servers keep running between chat turns and are found again via a state file.

use std::collections::BTreeMap;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};

use crate::setup::adjust_requirements;
pub use crate::version::OdooVersion;

mod databases;
mod sources;
mod ssh;
pub use databases::{session_database, set_session_database, DatabaseInfo, NewDatabase};
pub use sources::{
    release_version, BrokenSource, Edition, FoundSource, GithubAccess, NoAccess, SourceState,
    VersionInfo, ENTERPRISE_GIT_URL,
};

/// Odoo's community repository, over SSH with the app's own key (Odoo's repositories
/// are not downloaded over HTTPS).
pub const ODOO_GIT_URL: &str = "git@github.com:odoo/odoo.git";
/// Prefix of every database the runtime owns.
pub const DB_PREFIX: &str = "specs_";
/// Longest wait for a server to answer.
const START_TIMEOUT: Duration = Duration::from_secs(600);
/// PostgreSQL's limit on database names.
const MAX_NAME: usize = 63;
/// How much of a tool's output is shown when something fails.
const OUTPUT_TAIL: usize = 1500;
/// Written once a virtualenv has all its requirements installed. Versioned:
/// environments built before Python ran isolated (and might lack packages) carry
/// the old name and are rebuilt.
pub const VENV_READY: &str = ".requirements-installed-v2";

/// Modules Odoo needs at startup; checked after installing, so a broken environment
/// fails here with a clear message instead of when the server starts.
const CORE_IMPORTS: &str = "import babel, lxml, psycopg2, werkzeug, PIL";

/// Variables through which the launching shell would change what Python sees.
const PYTHON_ENV: [&str; 5] = [
    "PYTHONPATH",
    "PYTHONHOME",
    "PYTHONUSERBASE",
    "PYTHONSTARTUP",
    "VIRTUAL_ENV",
];

/// A command whose Python sees only its own environment, whoever launched the app:
/// no inherited search paths and no user site-packages.
fn isolated(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    for var in PYTHON_ENV {
        cmd.env_remove(var);
    }
    cmd.env("PYTHONNOUSERSITE", "1");
    cmd
}

/// A running Odoo server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub database: String,
    pub port: u16,
}

impl Running {
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

/// External programs the runtime calls (swappable in tests).
#[derive(Debug, Clone)]
pub struct Tools {
    pub git: PathBuf,
    pub python: PathBuf,
    pub psql: PathBuf,
    pub dropdb: PathBuf,
    pub ssh_keygen: PathBuf,
}

impl Default for Tools {
    /// The programs found on `PATH`.
    fn default() -> Self {
        Self {
            git: "git".into(),
            python: "python3".into(),
            psql: "psql".into(),
            dropdb: "dropdb".into(),
            ssh_keygen: "ssh-keygen".into(),
        }
    }
}

/// odoo-bin flags that load (or skip) demo data. Odoo 19 turned demo data off by
/// default and added `--with-demo`; older versions load it unless told not to.
pub fn demo_flags(version: &str, demo_data: bool) -> Vec<String> {
    if !demo_data {
        return vec!["--without-demo=all".into()];
    }
    let major = version.parse::<OdooVersion>().map_or(0, OdooVersion::major);
    if major >= 19 {
        vec!["--with-demo".into()]
    } else {
        vec![]
    }
}

/// What a database is made of: the Odoo it runs and the apps installed in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseSpec {
    pub version: String,
    /// Technical names, trimmed and without duplicates.
    pub modules: Vec<String>,
    pub demo_data: bool,
    pub enterprise: bool,
}

impl DatabaseSpec {
    pub fn new(version: &str, modules: &[String], demo_data: bool, enterprise: bool) -> Self {
        Self {
            version: version.into(),
            modules: clean_modules(modules),
            demo_data,
            enterprise,
        }
    }

    /// The name of the screenshot database made from this spec, e.g.
    /// `specs_19_0_sale_stock_demo`: the same spec always gets the same name.
    pub fn name(&self) -> String {
        let mut mods: Vec<&str> = self.modules.iter().map(String::as_str).collect();
        mods.sort_unstable();
        if mods.is_empty() {
            mods.push("base");
        }
        // Demo and no-demo data cannot share a database, so they get different names.
        // ("_demo": databases made before demo data was really loaded on Odoo 19 had no
        // suffix and are empty, so they are never reused.)
        let suffix = if self.demo_data { "_demo" } else { "_nodemo" };
        // Enterprise installs more modules (e.g. web_enterprise): its own databases.
        let edition = if self.enterprise { "_ee" } else { "" };
        let raw = format!(
            "{DB_PREFIX}{}_{}{edition}{suffix}",
            self.version,
            mods.join("_")
        );
        let name: String = raw
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        if name.len() <= MAX_NAME {
            return name;
        }
        // Too long: keep a readable prefix and make it unique with a hash of the full name.
        format!("{}_{:016x}", &name[..MAX_NAME - 17], fnv1a(&name))
    }
}

/// Module names trimmed, without empty ones or duplicates, in their first order.
fn clean_modules(modules: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in modules.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
        if !out.iter().any(|o| o == m) {
            out.push(m.to_string());
        }
    }
    out
}

/// What a `specs_*` name says about its database, for databases the catalog
/// does not know. Reads the names `database_name` makes (and older ones without
/// the demo suffix) and the numbered `specs_db_<version>_<n>` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DbName {
    /// "19.0", "saas-18.2"; empty when the name does not say.
    pub version: String,
    /// `None` when the name does not say (numbered or shortened with a hash).
    pub demo_data: Option<bool>,
    pub enterprise: Option<bool>,
}

impl DbName {
    pub fn parse(name: &str) -> Self {
        let rest = name.strip_prefix(DB_PREFIX).unwrap_or(name);
        let (rest, numbered) = match rest.strip_prefix("db_") {
            Some(rest) => (rest, true),
            None => (rest, false),
        };
        let parts: Vec<&str> = rest.split('_').collect();
        let digits = |p: Option<&&str>| {
            p.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        };
        let version = match parts.first() {
            Some(&"saas") if digits(parts.get(1)) && digits(parts.get(2)) => {
                format!("saas-{}.{}", parts[1], parts[2])
            }
            Some(_) if numbered && digits(parts.first()) => format!("{}.0", parts[0]),
            Some(_) if digits(parts.first()) && digits(parts.get(1)) => {
                format!("{}.{}", parts[0], parts[1])
            }
            _ => String::new(),
        };
        if numbered || is_hashed(name) {
            return Self {
                version,
                demo_data: None,
                enterprise: None,
            };
        }
        let (demo, base) = if let Some(base) = rest.strip_suffix("_nodemo") {
            (false, base)
        } else if let Some(base) = rest.strip_suffix("_demo") {
            (true, base)
        } else {
            (false, rest)
        };
        Self {
            version,
            demo_data: Some(demo),
            enterprise: Some(base.ends_with("_ee")),
        }
    }
}

/// Whether `database_name` shortened the name with a hash, dropping its suffixes.
fn is_hashed(name: &str) -> bool {
    name.len() == MAX_NAME
        && name.as_bytes()[MAX_NAME - 17] == b'_'
        && name[MAX_NAME - 16..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// An Odoo version as a branch name: `17.0`, `18.0`, `19.0`, `saas-18.2`…
fn validate_version(version: &str) -> Result<()> {
    version.parse::<OdooVersion>().map(|_| ())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    servers: BTreeMap<String, ServerEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServerEntry {
    port: u16,
    pid: u32,
}

#[derive(Debug, Clone)]
pub struct Runtime {
    root: PathBuf,
    tools: Tools,
    odoo_git_url: String,
    /// Optional enterprise source folder per version.
    enterprise: BTreeMap<String, PathBuf>,
    /// Where downloaded versions go, one folder each: `<version>/odoo`, `/enterprise`.
    downloads_dir: PathBuf,
    /// Longest wait for GitHub when only listing (versions, access).
    network_timeout: Duration,
    /// Each version's size and when it was measured: walking every file is slow.
    sizes: std::sync::Arc<std::sync::Mutex<BTreeMap<String, (u64, Instant)>>>,
}

impl Runtime {
    /// Downloads stay inside `root` unless `with_downloads_dir` says otherwise, so a
    /// runtime made for a test never writes in the person's home.
    pub fn new(root: impl Into<PathBuf>, tools: Tools) -> Self {
        let root = root.into();
        Self {
            downloads_dir: root.join("downloads"),
            root,
            tools,
            odoo_git_url: ODOO_GIT_URL.into(),
            enterprise: BTreeMap::new(),
            network_timeout: Duration::from_secs(20),
            sizes: Default::default(),
        }
    }

    /// The app's runtime: the usual folder, downloads in `~/odoo-versions`.
    pub fn for_app(root: impl Into<PathBuf>, tools: Tools) -> Self {
        Self::new(root, tools).with_downloads_dir(Self::default_downloads_dir())
    }

    /// `~/odoo-versions`: visible, laid out like odev's worktrees.
    pub fn default_downloads_dir() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("odoo-versions")
    }

    pub fn with_downloads_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.downloads_dir = dir.into();
        self
    }

    pub fn with_network_timeout(mut self, timeout: Duration) -> Self {
        self.network_timeout = timeout;
        self
    }

    /// Where downloaded versions go.
    pub fn downloads_dir(&self) -> &Path {
        &self.downloads_dir
    }

    /// `~/.local/share/odoo-dev-specs/runtime`
    pub fn default_root() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("odoo-dev-specs")
            .join("runtime")
    }

    pub fn with_odoo_git_url(mut self, url: impl Into<String>) -> Self {
        self.odoo_git_url = url.into();
        self
    }

    /// Add an enterprise source folder to the addons path of `version`.
    pub fn with_enterprise(mut self, version: &str, dir: impl Into<PathBuf>) -> Self {
        self.enterprise.insert(version.into(), dir.into());
        self
    }

    pub fn tools(&self) -> &Tools {
        &self.tools
    }

    /// Enterprise source of `version`: the one configured, or the complete one at
    /// its usual place, `sources/<version>/enterprise`.
    pub fn enterprise_dir(&self, version: &str) -> Option<PathBuf> {
        if let Some(dir) = self.enterprise.get(version) {
            return Some(dir.clone());
        }
        matches!(
            self.source_state(version, Edition::Enterprise),
            SourceState::Ready { .. }
        )
        .then(|| self.source_path(version, Edition::Enterprise))
    }

    pub fn source_dir(&self, version: &str) -> PathBuf {
        self.source_path(version, Edition::Community)
    }

    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    /// Odoo's Python packages are installed for this version.
    pub fn python_ready(&self, version: &str) -> bool {
        self.venv_dir(version).join(VENV_READY).is_file()
    }

    pub fn venv_dir(&self, version: &str) -> PathBuf {
        self.root.join("venvs").join(version)
    }

    fn state_dir(&self) -> PathBuf {
        self.root.join("state")
    }

    pub fn log_file(&self, database: &str) -> PathBuf {
        self.state_dir().join(format!("{database}.log"))
    }

    /// Source folders already downloaded, for the assistant to read.
    pub fn source_dirs(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = fs::read_dir(self.root.join("sources"))
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|version| {
                self.source_state(version, Edition::Community) != SourceState::Missing
            })
            .flat_map(|version| {
                std::iter::once(self.source_dir(&version)).chain(self.enterprise_dir(&version))
            })
            // A folder the user already had is a link: give the AI the real place,
            // so its search tools look inside rather than stop at the link.
            .map(|dir| dir.canonicalize().unwrap_or(dir))
            .collect();
        dirs.sort();
        dirs
    }

    /// The source of one version (Community, and Enterprise when there), as real
    /// folders: what the AI reads for a session of that version.
    pub fn source_dirs_for(&self, version: &str) -> Vec<PathBuf> {
        Edition::ALL
            .into_iter()
            .filter(|ed| matches!(self.source_state(version, *ed), SourceState::Ready { .. }))
            .map(|ed| {
                let dir = self.source_path(version, ed);
                dir.canonicalize().unwrap_or(dir)
            })
            .collect()
    }

    /// Download the Odoo source of `version` unless it is already there.
    pub fn ensure_source(&self, version: &str) -> Result<PathBuf> {
        self.download_source(version, Edition::Community, &mut |_| {})?;
        Ok(self.source_dir(version))
    }

    /// Create the virtualenv of `version` with Odoo's requirements unless it exists.
    /// Returns its Python interpreter.
    pub fn ensure_venv(&self, version: &str) -> Result<PathBuf> {
        let source = self.ensure_source(version)?;
        let venv = self.venv_dir(version);
        let python = venv.join("bin").join("python");
        if venv.join(VENV_READY).is_file() {
            return Ok(python);
        }
        let _ = fs::remove_dir_all(&venv);
        fs::create_dir_all(venv.parent().expect("venv dir has a parent"))?;
        let venv_arg = venv.display().to_string();
        self.run_to_end(&self.tools.python, &["-m", "venv", &venv_arg])
            .with_context(|| {
                format!("Could not create the Python environment for Odoo {version}.")
            })?;

        let requirements = fs::read_to_string(source.join("requirements.txt"))
            .context("The Odoo source has no requirements.txt.")?;
        let adjusted = venv.join("requirements.txt");
        fs::write(&adjusted, adjust_requirements(&requirements))?;
        let adjusted_arg = adjusted.display().to_string();
        self.run_to_end(
            &python,
            &["-m", "pip", "install", "--quiet", "-r", &adjusted_arg],
        )
        .with_context(|| format!("Could not install the Python packages for Odoo {version}."))?;
        self.run_to_end(&python, &["-c", CORE_IMPORTS])
            .with_context(|| format!("The Python packages for Odoo {version} are incomplete."))?;
        fs::write(venv.join(VENV_READY), "")?;
        self.forget_size(version);
        Ok(python)
    }

    /// The runtime's own databases (`specs_*`).
    pub fn databases(&self) -> Result<Vec<String>> {
        Ok(self
            .psql("postgres", "SELECT datname FROM pg_database")?
            .into_iter()
            .filter(|n| n.starts_with(DB_PREFIX))
            .collect())
    }

    /// Create the database with these modules unless it exists. Returns its name.
    /// `demo_data` loads Odoo's demo records; demo and no-demo are separate databases.
    pub fn ensure_database(
        &self,
        version: &str,
        modules: &[String],
        demo_data: bool,
    ) -> Result<String> {
        validate_version(version)?;
        // Several assistants (sessions, providers) can ask at the same moment: one
        // at a time per version sets up the source, Python environment and database,
        // so none sees a half-installed environment or a database still being built.
        let _setup = self.setup_lock(version)?;
        let spec = DatabaseSpec::new(
            version,
            modules,
            demo_data,
            self.enterprise_available(version),
        );
        let name = spec.name();
        if !self.databases()?.contains(&name) {
            self.install(&name, &spec)?;
        }
        self.remember_auto(&name, spec)?;
        Ok(name)
    }

    /// Drop one of the runtime's databases and its files, and forget it.
    pub fn delete_database(&self, name: &str) -> Result<()> {
        // Never while the version's setup (create, reset, install) works on it.
        let version = self.database_version(name);
        let _setup = self.setup_lock(&version)?;
        self.drop_database(name)?;
        self.forget(name)
    }

    /// Start the database's server (or reuse the running one) and wait until it answers.
    pub fn ensure_running(&self, version: &str, database: &str) -> Result<Running> {
        validate_version(version)?;
        if let Some(running) = self.already_running(database) {
            return Ok(running);
        }
        // Another process may be starting the same server: wait, then look again.
        let setup = self.setup_lock(version)?;
        if let Some(running) = self.already_running(database) {
            return Ok(running);
        }
        if let Some(entry) = self.load_state()?.servers.get(database).cloned() {
            if is_alive(entry.pid) {
                // Recorded by a start still in progress: wait for it, not the lock.
                drop(setup);
                return self.wait_until_answering(database, &entry, || Ok(is_alive(entry.pid)));
            }
        }
        let python = self.ensure_venv(version)?;
        let port = free_port()?;
        let mut args = self.odoo_args(version, database, self.runs_enterprise(database));
        args.extend(["--http-port".into(), port.to_string()]);

        fs::create_dir_all(self.state_dir())?;
        let log = fs::File::create(self.log_file(database)).context("creating the server log")?;
        let child = isolated(&python)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            // Own process group, so stopping it also stops Odoo's worker processes.
            .process_group(0)
            .spawn()
            .with_context(|| format!("Could not start Odoo {version}."))?;
        let mut starting = Starting {
            runtime: self,
            database,
            child: Some(child),
        };
        let entry = ServerEntry {
            port,
            pid: starting.pid(),
        };
        self.edit_state(|s| {
            s.servers.insert(database.into(), entry.clone());
            Ok(())
        })?;
        // Recorded: others now wait for this server instead of the version's lock.
        drop(setup);
        let running = self.wait_until_answering(database, &entry, || starting.alive())?;
        starting.succeeded();
        Ok(running)
    }

    /// Wait until the recorded server answers; fails when `alive` says it died or
    /// after `START_TIMEOUT`.
    fn wait_until_answering(
        &self,
        database: &str,
        entry: &ServerEntry,
        mut alive: impl FnMut() -> Result<bool>,
    ) -> Result<Running> {
        let started = Instant::now();
        while !answers(entry.port) {
            if !alive()? {
                bail!("Odoo stopped while starting:\n{}", self.log_tail(database));
            }
            if started.elapsed() > START_TIMEOUT {
                bail!(
                    "Odoo did not start within {} s:\n{}",
                    START_TIMEOUT.as_secs(),
                    self.log_tail(database)
                );
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Ok(Running {
            database: database.into(),
            port: entry.port,
        })
    }

    /// Stop every server started from this runtime folder.
    pub fn stop_all(&self) -> Result<()> {
        self.edit_state(|state| {
            for entry in std::mem::take(&mut state.servers).values() {
                signal_group(entry.pid, libc::SIGTERM);
            }
            Ok(())
        })
    }

    /// Common `odoo-bin` arguments: program, database, addons path, data dir.
    /// `enterprise` adds the enterprise source, when this computer has it.
    fn odoo_args(&self, version: &str, database: &str, enterprise: bool) -> Vec<String> {
        let source = self.source_dir(version);
        // The client's modules first, so theirs win over a same-named one.
        let mut addons: Vec<String> = self
            .load_catalog()
            .get(database)
            .map(|i| i.extra_addons.clone())
            .unwrap_or_default();
        if let Some(dir) = self.enterprise_dir(version).filter(|_| enterprise) {
            addons.push(dir.display().to_string());
        }
        addons.push(source.join("addons").display().to_string());
        vec![
            source.join("odoo-bin").display().to_string(),
            "-d".into(),
            database.into(),
            "--addons-path".into(),
            addons.join(","),
            "--data-dir".into(),
            self.data_dir().display().to_string(),
            "--log-level=warn".into(),
        ]
    }

    /// The database's server, if it is recorded, alive and answering.
    fn already_running(&self, database: &str) -> Option<Running> {
        let state = self.load_state().ok()?;
        let entry = state.servers.get(database)?;
        (is_alive(entry.pid) && answers(entry.port)).then(|| Running {
            database: database.into(),
            port: entry.port,
        })
    }

    /// Exclusive lock on setting up one Odoo version, shared by every process using
    /// this runtime folder. Released when the returned file is dropped.
    fn setup_lock(&self, version: &str) -> Result<fs::File> {
        fs::create_dir_all(self.state_dir())?;
        let path = self.state_dir().join(format!("setup-{version}.lock"));
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))?;
        file.lock()
            .with_context(|| format!("waiting for {}", path.display()))?;
        Ok(file)
    }

    fn state_file(&self) -> PathBuf {
        self.state_dir().join("servers.json")
    }

    /// The recorded servers. A missing file is an empty list; an unreadable one is
    /// an error, so it is never overwritten by an empty list (orphaning servers).
    fn load_state(&self) -> Result<State> {
        read_json(&self.state_file()).context("reading the server list")
    }

    /// Change the recorded servers under a lock shared by every process using
    /// this runtime folder (the app, the MCP server, the screenshot tool).
    fn edit_state<T>(&self, change: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        self.edit_json(&self.state_file(), "servers.lock", change)
            .context("saving the server list")
    }

    /// Read-modify-write of a JSON file in the state folder, holding the
    /// `lock_name` file lock throughout. Keep `change` quick: other processes wait.
    fn edit_json<S, T>(
        &self,
        path: &Path,
        lock_name: &str,
        change: impl FnOnce(&mut S) -> Result<T>,
    ) -> Result<T>
    where
        S: Default + Serialize + serde::de::DeserializeOwned,
    {
        fs::create_dir_all(self.state_dir())?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.state_dir().join(lock_name))?;
        lock.lock()
            .with_context(|| format!("waiting for {lock_name}"))?;
        let mut value: S = read_json(path)?;
        let out = change(&mut value)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&value)?)?;
        fs::rename(&tmp, path)?;
        Ok(out)
    }

    fn log_tail(&self, database: &str) -> String {
        tail(&fs::read_to_string(self.log_file(database)).unwrap_or_default())
    }

    /// Run one SQL statement in `database`; its result rows, trimmed, without empty ones.
    fn psql(&self, database: &str, sql: &str) -> Result<Vec<String>> {
        let out = self.run_to_end(&self.tools.psql, &["-d", database, "-At", "-c", sql])?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect())
    }

    /// Run a program to completion without a terminal, so it can never wait for input.
    fn run_to_end(&self, program: &Path, args: &[&str]) -> Result<String> {
        let out = isolated(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .with_context(|| format!("Could not run {}. Is it installed?", program.display()))?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            bail!(
                "{} failed:\n{}",
                program.display(),
                tail(&format!("{stdout}{stderr}"))
            );
        }
        Ok(stdout)
    }
}

/// A JSON file's value; the default when the file does not exist.
fn read_json<S: Default + serde::de::DeserializeOwned>(path: &Path) -> Result<S> {
    match fs::read_to_string(path) {
        Ok(text) => {
            serde_json::from_str(&text).with_context(|| format!("{} is damaged", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(S::default()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn tail(text: &str) -> String {
    let text = text.trim();
    let start = text
        .char_indices()
        .rev()
        .nth(OUTPUT_TAIL - 1)
        .map_or(0, |(i, _)| i);
    text[start..].to_string()
}

/// A server spawned but not answering yet. Unless it `succeeded`, dropping it
/// kills its process group and removes its entry, so a failed or abandoned
/// start leaves neither a process nor a record behind.
struct Starting<'a> {
    runtime: &'a Runtime,
    database: &'a str,
    child: Option<std::process::Child>,
}

impl Starting<'_> {
    fn pid(&self) -> u32 {
        self.child.as_ref().map_or(0, std::process::Child::id)
    }

    fn alive(&mut self) -> Result<bool> {
        Ok(match self.child.as_mut() {
            Some(child) => child.try_wait()?.is_none(),
            None => false,
        })
    }

    fn succeeded(mut self) {
        self.child = None;
    }
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let pid = child.id();
        signal_group(pid, libc::SIGKILL);
        let _ = child.wait();
        let _ = self.runtime.edit_state(|s| {
            if s.servers.get(self.database).is_some_and(|e| e.pid == pid) {
                s.servers.remove(self.database);
            }
            Ok(())
        });
    }
}

/// Whether the process exists and is not a zombie (an exited child of this
/// process that nobody waited for still "exists" for `kill(pid, 0)`).
fn is_alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    let exists = libc::pid_t::try_from(pid).is_ok_and(|pid| unsafe { libc::kill(pid, 0) } == 0);
    exists
        && fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |stat| {
            // The state follows the command name, which is in parentheses.
            stat.rsplit_once(')')
                .is_none_or(|(_, rest)| !rest.trim_start().starts_with('Z'))
        })
}

/// Send `signal` to the process group a server leads.
fn signal_group(pid: u32, signal: libc::c_int) {
    if let Ok(pid) = libc::pid_t::try_from(pid) {
        // SAFETY: only sends a signal to a process group we created.
        unsafe {
            libc::killpg(pid, signal);
        }
    }
}

fn answers(port: u16) -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(200)).is_ok()
}

fn free_port() -> Result<u16> {
    Ok(TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database_name(version: &str, modules: &[String], demo: bool, ee: bool) -> String {
        DatabaseSpec::new(version, modules, demo, ee).name()
    }

    #[test]
    fn database_names_are_stable_and_readable() {
        let a = database_name(
            "19.0",
            &["stock".into(), "sale_management".into()],
            true,
            false,
        );
        let b = database_name(
            "19.0",
            &["sale_management".into(), "stock".into(), "stock".into()],
            true,
            false,
        );
        assert_eq!(a, b, "order and duplicates do not matter");
        assert_eq!(a, "specs_19_0_sale_management_stock_demo");
        assert_eq!(
            database_name("18.0", &[], true, false),
            "specs_18_0_base_demo"
        );
        assert_eq!(
            database_name("18.0", &[], false, false),
            "specs_18_0_base_nodemo"
        );
        assert_eq!(
            database_name("19.0", &[], true, true),
            "specs_19_0_base_ee_demo"
        );
        let many: Vec<String> = (0..20).map(|i| format!("module_number_{i}")).collect();
        let long = database_name("19.0", &many, true, false);
        assert!(long.len() <= MAX_NAME, "PostgreSQL limit: {long}");
        assert_ne!(long, database_name("19.0", &many[..19], true, false));
    }

    #[test]
    fn database_names_decode_what_they_encode() {
        for (version, modules, demo, ee) in [
            ("19.0", vec!["sale".to_string()], true, false),
            ("19.0", vec![], false, true),
            ("saas-18.2", vec!["stock".to_string()], true, true),
            ("17.0", vec!["x_ee_y".to_string()], false, false),
        ] {
            let name = database_name(version, &modules, demo, ee);
            let decoded = DbName::parse(&name);
            assert_eq!(decoded.version, version, "{name}");
            assert_eq!(decoded.demo_data, Some(demo), "{name}");
            assert_eq!(decoded.enterprise, Some(ee), "{name}");
        }
    }

    #[test]
    fn hashed_and_older_names_decode_what_they_still_say() {
        let many: Vec<String> = (0..20).map(|i| format!("x_ee_module_{i}")).collect();
        let hashed = DbName::parse(&database_name("saas-18.2", &many, true, false));
        assert_eq!(hashed.version, "saas-18.2");
        assert_eq!((hashed.demo_data, hashed.enterprise), (None, None));
        // Made before the demo suffix: no demo data, community.
        let old = DbName::parse("specs_19_0_sale");
        assert_eq!(old.version, "19.0");
        assert_eq!((old.demo_data, old.enterprise), (Some(false), Some(false)));
        assert_eq!(DbName::parse("specs_db_19_3").version, "19.0");
        assert_eq!(DbName::parse("specs_db_saas_18_2_1").version, "saas-18.2");
        assert_eq!(DbName::parse("specs_whatever").version, "");
    }

    #[test]
    fn demo_data_flags_follow_the_odoo_version() {
        // Odoo 19 stopped loading demo data by default: it must be asked for.
        assert_eq!(demo_flags("19.0", true), ["--with-demo"]);
        assert_eq!(demo_flags("saas-19.2", true), ["--with-demo"]);
        // Before 19 demo data was the default.
        assert!(demo_flags("18.0", true).is_empty());
        assert!(demo_flags("17.0", true).is_empty());
        for v in ["17.0", "18.0", "19.0"] {
            assert_eq!(demo_flags(v, false), ["--without-demo=all"]);
        }
    }
}
