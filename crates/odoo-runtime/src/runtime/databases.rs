//! Databases the user manages from the app: a catalog with each database's friendly
//! name and details (next to the servers' state), and the actions on them: create,
//! rename, duplicate, reset, stop, delete and installing missing apps.
//!
//! A database is only ever made fresh or copied from another local one: there is no
//! way in to restore a client's backup, so customer data never reaches the assistant.

use super::*;

const CATALOG: &str = "databases.json";
/// In a session folder: the database the session's screenshots use.
const SESSION_FILE: &str = "odoo.json";
/// Longest wait for a stopped server to let go of its database.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// One database, as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct DatabaseInfo {
    /// PostgreSQL name, always `specs_*`.
    pub name: String,
    /// The name people see, e.g. "Sales demo".
    pub label: String,
    pub version: String,
    /// Apps asked for (technical names).
    pub modules: Vec<String>,
    pub demo_data: bool,
    pub enterprise: bool,
    /// Made by the assistant for screenshots rather than by a person.
    pub auto: bool,
    /// Folders of the client's modules this database runs with (its project's).
    #[serde(default)]
    pub extra_addons: Vec<String>,
    /// Unix time in milliseconds.
    pub created_at: u64,
    pub last_used: u64,
    #[serde(default, skip_deserializing)]
    pub size_bytes: u64,
    #[serde(default, skip_deserializing)]
    pub running: bool,
}

/// What the "New database" form asks for.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct NewDatabase {
    pub label: String,
    pub version: String,
    pub modules: Vec<String>,
    pub demo_data: bool,
    /// Run with the enterprise source (only where this computer has it).
    #[serde(default)]
    pub enterprise: bool,
}

impl DatabaseInfo {
    /// A database as first recorded: just made, used now.
    fn new(name: &str, label: String, spec: DatabaseSpec, auto: bool) -> Self {
        Self {
            name: name.into(),
            label,
            version: spec.version,
            modules: spec.modules,
            demo_data: spec.demo_data,
            enterprise: spec.enterprise,
            auto,
            extra_addons: Vec::new(),
            created_at: now_ms(),
            last_used: now_ms(),
            size_bytes: 0,
            running: false,
        }
    }

    fn spec(&self) -> DatabaseSpec {
        DatabaseSpec::new(
            &self.version,
            &self.modules,
            self.demo_data,
            self.enterprise,
        )
    }
}

type Catalog = BTreeMap<String, DatabaseInfo>;

/// The database a session's screenshots use; `None` means Auto.
pub fn session_database(session_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(session_dir.join(SESSION_FILE)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value["database"].as_str().map(String::from)
}

/// Choose the session's database (`None` = Auto).
pub fn set_session_database(session_dir: &Path, database: Option<&str>) -> Result<()> {
    let path = session_dir.join(SESSION_FILE);
    match database {
        None => match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
        Some(name) => {
            let tmp = path.with_extension("json.tmp");
            fs::write(&tmp, serde_json::json!({ "database": name }).to_string())?;
            fs::rename(&tmp, &path).context("saving the session's database")
        }
    }
}

impl Runtime {
    /// Every `specs_*` database with its details, the user's own first, then the
    /// most recently used. Only reads: databases the catalog does not know are
    /// shown as their name says until `adopt_unknown_databases` records them.
    pub fn list_databases(&self) -> Result<Vec<DatabaseInfo>> {
        let catalog = self.load_catalog();
        let mut list: Vec<DatabaseInfo> = self
            .database_sizes()?
            .into_iter()
            .map(|(name, size)| {
                let mut info = catalog
                    .get(&name)
                    .cloned()
                    .unwrap_or_else(|| self.unknown(&name));
                info.size_bytes = size;
                info.running = self.already_running(&name).is_some();
                info
            })
            .collect();
        list.sort_by(|a, b| a.auto.cmp(&b.auto).then(b.last_used.cmp(&a.last_used)));
        Ok(list)
    }

    /// Record the databases older app versions left behind: those the catalog never
    /// saw, with the apps found in them, and automatic ones whose demo-data flag
    /// was written wrong (their name says it). Run once when the app starts.
    pub fn adopt_unknown_databases(&self) -> Result<()> {
        let catalog = self.load_catalog();
        let found: Vec<DatabaseInfo> = self
            .databases()?
            .into_iter()
            .filter(|name| !catalog.contains_key(name))
            .filter_map(|name| self.discover(&name))
            .collect();
        self.edit_catalog(|c| {
            for info in found {
                c.entry(info.name.clone()).or_insert(info);
            }
            for (name, info) in c.iter_mut() {
                if info.auto && !name.starts_with(&format!("{DB_PREFIX}db_")) {
                    info.demo_data = DbName::parse(name).demo_data.unwrap_or(false);
                }
            }
            Ok(())
        })
    }

    /// Details of one database.
    pub fn database_info(&self, name: &str) -> Result<DatabaseInfo> {
        ensure!(
            self.databases()?.iter().any(|n| n == name),
            "The database {name} does not exist any more."
        );
        Ok(self
            .load_catalog()
            .get(name)
            .cloned()
            .unwrap_or_else(|| self.unknown(name)))
    }

    /// A new database with a friendly name, made fresh with the chosen apps.
    pub fn create_database(&self, new: &NewDatabase) -> Result<DatabaseInfo> {
        validate_version(&new.version)?;
        let label = new.label.trim();
        ensure!(!label.is_empty(), "Give the database a name.");
        ensure!(
            !new.enterprise || self.enterprise_available(&new.version),
            "Enterprise is not available for Odoo {} on this computer.",
            new.version
        );
        let _setup = self.setup_lock(&new.version)?;
        let name = self.numbered_name(&new.version)?;
        let spec = DatabaseSpec::new(&new.version, &new.modules, new.demo_data, new.enterprise);
        self.install(&name, &spec)?;
        let info = DatabaseInfo::new(&name, label.into(), spec, false);
        self.edit_catalog(|c| {
            c.insert(name, info.clone());
            Ok(())
        })?;
        Ok(info)
    }

    pub fn rename_database(&self, name: &str, label: &str) -> Result<()> {
        let label = label.trim();
        ensure!(!label.is_empty(), "Give the database a name.");
        let mut info = self.database_info(name)?;
        info.label = label.into();
        self.edit_catalog(|c| {
            c.insert(name.into(), info);
            Ok(())
        })
    }

    /// A copy of the database and its files under a new name, e.g. before an experiment.
    pub fn duplicate_database(&self, name: &str, label: &str) -> Result<DatabaseInfo> {
        let label = label.trim();
        ensure!(!label.is_empty(), "Give the copy a name.");
        let source = self.database_info(name)?;
        let _setup = self.setup_lock(&source.version)?;
        // PostgreSQL copies only a database nobody is connected to.
        self.stop_database(name)?;
        let copy = self.numbered_name(&source.version)?;
        self.psql(
            "postgres",
            &format!("CREATE DATABASE \"{copy}\" TEMPLATE \"{name}\""),
        )
        .context("Could not copy the database.")?;
        let info = DatabaseInfo {
            name: copy.clone(),
            label: label.into(),
            auto: false,
            created_at: now_ms(),
            last_used: now_ms(),
            ..source
        };
        let finish = || -> Result<()> {
            let files = self.data_dir().join("filestore");
            if files.join(name).is_dir() {
                copy_dir(&files.join(name), &files.join(&copy))
                    .context("Could not copy the database's files.")?;
            }
            self.edit_catalog(|c| {
                c.insert(copy.clone(), info.clone());
                Ok(())
            })
        };
        if let Err(e) = finish() {
            // A half-made copy would later be listed as a database of its own.
            let _ = self.drop_database(&copy);
            return Err(e);
        }
        Ok(info)
    }

    /// Back to a fresh database with the same name and apps; everything done in it is lost.
    pub fn reset_database(&self, name: &str) -> Result<()> {
        let info = self.database_info(name)?;
        let _setup = self.setup_lock(&info.version)?;
        self.drop_database(name)?;
        self.install(name, &info.spec())?;
        self.edit_catalog(|c| {
            c.insert(
                name.into(),
                DatabaseInfo {
                    created_at: now_ms(),
                    ..info
                },
            );
            Ok(())
        })
    }

    /// Stop the database's server, if it runs, and wait until it has let go: asked
    /// politely first, killed when it does not stop within `STOP_TIMEOUT`. The
    /// entry is removed only once the server is gone.
    pub fn stop_database(&self, name: &str) -> Result<()> {
        let Some(entry) = self.load_state()?.servers.get(name).cloned() else {
            return Ok(());
        };
        let stopped = |timeout: Duration| {
            let started = Instant::now();
            while is_alive(entry.pid) || answers(entry.port) {
                if started.elapsed() > timeout {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            true
        };
        signal_group(entry.pid, libc::SIGTERM);
        if !stopped(STOP_TIMEOUT) {
            signal_group(entry.pid, libc::SIGKILL);
            ensure!(
                stopped(STOP_TIMEOUT),
                "The Odoo server of {name} (process {}) did not stop.",
                entry.pid
            );
        }
        self.edit_state(|s| {
            if s.servers.get(name).is_some_and(|e| e.pid == entry.pid) {
                s.servers.remove(name);
            }
            Ok(())
        })
    }

    /// The folders of client modules the database runs with, before Odoo's own.
    /// A running server is stopped, to start again with them.
    pub fn set_extra_addons(&self, name: &str, folders: &[PathBuf]) -> Result<()> {
        let info = self.database_info(name)?;
        let extra: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
        if info.extra_addons == extra {
            return Ok(());
        }
        self.stop_database(name)?;
        self.edit_catalog(|c| {
            c.insert(
                name.into(),
                DatabaseInfo {
                    extra_addons: extra,
                    ..info
                },
            );
            Ok(())
        })
    }

    /// Install the apps the database does not have yet (stops its server first).
    pub fn install_missing(&self, name: &str, modules: &[String]) -> Result<()> {
        let info = self.database_info(name)?;
        let installed = self.installed_modules(name)?;
        let missing: Vec<String> = clean_modules(modules)
            .into_iter()
            .filter(|m| !installed.contains(m))
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        self.run_modules(&info, "-i", &missing).with_context(|| {
            format!(
                "Could not install {} in {}.",
                missing.join(", "),
                info.label
            )
        })?;
        let mut modules = info.modules.clone();
        modules.extend(missing);
        self.edit_catalog(|c| {
            c.insert(
                name.into(),
                DatabaseInfo {
                    modules: clean_modules(&modules),
                    ..info
                },
            );
            Ok(())
        })
    }

    /// Update installed modules whose files changed (`-u`; stops its server first).
    pub fn update_modules(&self, name: &str, modules: &[String]) -> Result<()> {
        let modules = clean_modules(modules);
        if modules.is_empty() {
            return Ok(());
        }
        let info = self.database_info(name)?;
        self.run_modules(&info, "-u", &modules)
            .with_context(|| format!("Could not update {} in {}.", modules.join(", "), info.label))
    }

    /// Run odoo-bin once on the database with `-i` or `-u` and the modules.
    fn run_modules(&self, info: &DatabaseInfo, flag: &str, modules: &[String]) -> Result<()> {
        let _setup = self.setup_lock(&info.version)?;
        self.stop_database(&info.name)?;
        let python = self.ensure_venv(&info.version)?;
        let mut args = self.odoo_args(&info.version, &info.name, info.enterprise);
        args.extend([flag.into(), modules.join(",")]);
        args.extend(demo_flags(&info.version, info.demo_data));
        args.push("--stop-after-init".into());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.run_to_end(&python, &args).map(drop)
    }

    /// The database for a session that has none yet: the most recently used one of
    /// the version, with the apps it lacks installed; or, when the version has none,
    /// a new numbered one ("db-19-1") with those apps.
    pub fn database_for_version(
        &self,
        version: &str,
        modules: &[String],
        demo_data: bool,
    ) -> Result<String> {
        validate_version(version)?;
        let mut candidates: Vec<DatabaseInfo> = self
            .list_databases()?
            .into_iter()
            .filter(|d| d.version == version && d.demo_data == demo_data)
            .collect();
        candidates.sort_by(|a, b| {
            (b.last_used, b.created_at, &b.name).cmp(&(a.last_used, a.created_at, &a.name))
        });
        // A database with no Odoo in it (an interrupted creation, one made by hand)
        // would fail every screenshot: skip it.
        let existing = candidates
            .into_iter()
            .find(|d| self.installed_modules(&d.name).is_ok());
        if let Some(db) = existing {
            self.install_missing(&db.name, modules)?;
            return Ok(db.name);
        }
        let made = self.create_database(&NewDatabase {
            label: self.suggested_label(version)?,
            version: version.into(),
            modules: modules.to_vec(),
            demo_data,
            // Like the assistant's databases always were: enterprise where it is set up.
            enterprise: self.enterprise_available(version),
        })?;
        Ok(made.name)
    }

    /// Open a database for the person: start its Odoo, note it was used, and give
    /// the address of its login page.
    ///
    /// # Errors
    /// The database is unknown, or its Odoo could not start.
    pub fn open_database(&self, name: &str) -> Result<String> {
        let info = self.database_info(name)?;
        self.touch_database(name)?;
        Ok(format!(
            "{}/web/login",
            self.ensure_running(&info.version, name)?.url()
        ))
    }

    /// Note that the database was just used (for the list's order).
    pub fn touch_database(&self, name: &str) -> Result<()> {
        let fallback = self.unknown(name);
        self.edit_catalog(|c| {
            c.entry(name.into()).or_insert(fallback).last_used = now_ms();
            Ok(())
        })
    }

    /// Record a database made for screenshots (no-op when already known).
    pub(super) fn remember_auto(&self, name: &str, spec: DatabaseSpec) -> Result<()> {
        let label = if spec.modules.is_empty() {
            format!("Auto {}", spec.version)
        } else {
            format!("Auto {}: {}", spec.version, spec.modules.join(", "))
        };
        self.edit_catalog(|c| {
            c.entry(name.into())
                .or_insert_with(|| DatabaseInfo::new(name, label, spec, true));
            Ok(())
        })
    }

    pub(super) fn forget(&self, name: &str) -> Result<()> {
        self.edit_catalog(|c| {
            c.remove(name);
            Ok(())
        })
    }

    /// Run `odoo-bin -i` to make the database; a half-made one is removed on failure.
    pub(super) fn install(&self, name: &str, spec: &DatabaseSpec) -> Result<()> {
        let version = &spec.version;
        let python = self.ensure_venv(version)?;
        let mods = if spec.modules.is_empty() {
            "base".to_string()
        } else {
            spec.modules.join(",")
        };
        let mut args = self.odoo_args(version, name, spec.enterprise);
        args.extend(["-i".into(), mods.clone()]);
        args.extend(demo_flags(version, spec.demo_data));
        args.push("--stop-after-init".into());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Err(e) = self.run_to_end(&python, &args) {
            // odoo-bin creates the PostgreSQL database before installing modules:
            // remove the half-made one so it is never taken for a ready database.
            let _ = self.drop_database(name);
            return Err(e.context(format!(
                "Could not create the Odoo {version} database with {mods}."
            )));
        }
        Ok(())
    }

    /// Drop the PostgreSQL database and its files (catalog untouched).
    pub(super) fn drop_database(&self, name: &str) -> Result<()> {
        ensure!(
            name.starts_with(DB_PREFIX),
            "Only databases made by this app can be deleted."
        );
        self.stop_database(name)?;
        self.run_to_end(&self.tools.dropdb, &["--if-exists", name])?;
        let _ = fs::remove_dir_all(self.data_dir().join("filestore").join(name));
        Ok(())
    }

    /// A database the catalog never saw (made by an older app version), with the
    /// version and apps read from the database itself; `None` when it holds no Odoo.
    fn discover(&self, name: &str) -> Option<DatabaseInfo> {
        let mut info = self.unknown(name);
        // The database knows its version best (as odev reads it).
        if let Some(version) = self
            .psql(
                name,
                "SELECT latest_version FROM ir_module_module WHERE name = 'base'",
            )
            .ok()
            .and_then(|rows| OdooVersion::from_module_version(rows.first()?))
        {
            info.version = version.to_string();
        }
        let apps = self.installed_apps(name).ok()?;
        if !apps.is_empty() {
            info.label = format!("{}: {}", info.label, apps.join(", "));
        }
        info.modules = apps;
        Some(info)
    }

    fn unknown(&self, name: &str) -> DatabaseInfo {
        let decoded = DbName::parse(name);
        DatabaseInfo {
            name: name.into(),
            label: format!("Auto {}", decoded.version).trim().to_string(),
            enterprise: decoded.enterprise.unwrap_or(false),
            demo_data: decoded.demo_data.unwrap_or(false),
            version: decoded.version,
            modules: Vec::new(),
            auto: true,
            extra_addons: Vec::new(),
            created_at: 0,
            last_used: 0,
            size_bytes: 0,
            running: false,
        }
    }

    fn database_sizes(&self) -> Result<Vec<(String, u64)>> {
        let rows = self.psql(
            "postgres",
            "SELECT datname, pg_database_size(datname) FROM pg_database",
        )?;
        Ok(rows
            .iter()
            .filter_map(|line| {
                let mut cols = line.split('|');
                let name = cols.next()?.trim();
                let size = cols.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
                name.starts_with(DB_PREFIX)
                    .then(|| (name.to_string(), size))
            })
            .collect())
    }

    /// The installed modules that are apps (Sales, Inventory…), not technical ones.
    fn installed_apps(&self, name: &str) -> Result<Vec<String>> {
        self.psql(
            name,
            "SELECT name FROM ir_module_module WHERE state = 'installed' AND application ORDER BY name",
        )
    }

    /// Every module installed on the database, apps or not.
    pub fn installed_modules(&self, name: &str) -> Result<Vec<String>> {
        self.psql(
            name,
            "SELECT name FROM ir_module_module WHERE state = 'installed'",
        )
    }

    /// The modules Odoo ships for a version (with the enterprise ones when asked
    /// and this computer has them), sorted: what a client module may depend on
    /// besides the client's own.
    pub fn standard_modules(&self, version: &str, enterprise: bool) -> Vec<String> {
        let source = self.source_dir(version);
        let mut dirs = vec![source.join("addons"), source.join("odoo/addons")];
        dirs.extend(self.enterprise_dir(version).filter(|_| enterprise));
        let mut modules: Vec<String> = dirs
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|entries| entries.flatten())
            .filter(|e| e.path().join("__manifest__.py").is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        modules.sort();
        modules.dedup();
        modules
    }

    /// Whether this computer has the enterprise source for the version.
    pub fn enterprise_available(&self, version: &str) -> bool {
        self.enterprise_dir(version).is_some()
    }

    /// Whether the database runs with enterprise: as recorded, or for databases the
    /// catalog never saw, as their name says.
    pub(super) fn runs_enterprise(&self, database: &str) -> bool {
        self.load_catalog().get(database).map_or_else(
            || DbName::parse(database).enterprise.unwrap_or(false),
            |info| info.enterprise,
        )
    }

    /// The name the "New database" form suggests: "db-19-1", "db-19-2"…
    pub fn suggested_label(&self, version: &str) -> Result<String> {
        validate_version(version)?;
        let short = version.strip_suffix(".0").unwrap_or(version);
        Ok(format!("db-{short}-{}", self.next_number(version)?))
    }

    /// `specs_db_19_<n>`: numbered per version, after the highest number in use.
    fn numbered_name(&self, version: &str) -> Result<String> {
        Ok(format!(
            "{}{}",
            number_prefix(version),
            self.next_number(version)?
        ))
    }

    fn next_number(&self, version: &str) -> Result<u32> {
        let prefix = number_prefix(version);
        let highest = self
            .databases()?
            .into_iter()
            .chain(self.load_catalog().into_keys())
            .filter_map(|n| n.strip_prefix(&prefix)?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        Ok(highest + 1)
    }

    fn catalog_path(&self) -> PathBuf {
        self.state_dir().join(CATALOG)
    }

    /// The database's Odoo version: as recorded, else as its name says ("" when
    /// neither knows).
    pub(super) fn database_version(&self, name: &str) -> String {
        self.load_catalog()
            .get(name)
            .map_or_else(|| DbName::parse(name).version, |info| info.version.clone())
    }

    pub(super) fn load_catalog(&self) -> Catalog {
        fs::read_to_string(self.catalog_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Change the catalog under a lock shared by the app and the screenshot tool.
    fn edit_catalog<T>(&self, change: impl FnOnce(&mut Catalog) -> Result<T>) -> Result<T> {
        self.edit_json(&self.catalog_path(), "catalog.lock", change)
            .context("saving the database list")
    }
}

/// "19.0" -> "specs_db_19_", "saas-18.2" -> "specs_db_saas_18_2_".
fn number_prefix(version: &str) -> String {
    let short = version.strip_suffix(".0").unwrap_or(version);
    let short: String = short
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("{DB_PREFIX}db_{short}_")
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
