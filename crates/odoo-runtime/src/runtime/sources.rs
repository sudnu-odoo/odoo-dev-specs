//! The Odoo source of each version, Community and Enterprise, laid out like odev
//! but light enough for any laptop:
//!
//! ```text
//! sources/repos/odoo, sources/repos/enterprise   one shared repository per edition,
//!                                                holding only the latest commit of
//!                                                each version used (no history)
//! sources/<version>/odoo, .../enterprise         a worktree per version
//! ```
//! Versions share every identical file, so another version costs little download.
//! Everything goes over SSH with the app's own key. Without access the download
//! fails with [`NoAccess`], shown as "not available yet", never as a crash.
//! A folder the person already has (e.g. an odev worktree) can be used instead,
//! and is then never changed by the app.

use std::io::Read;

use anyhow::anyhow;

use super::*;

/// Private repository of Odoo Enterprise.
pub const ENTERPRISE_GIT_URL: &str = "git@github.com:odoo/enterprise.git";

/// Oldest major version the app offers.
const OLDEST_MAJOR: u32 = 17;

/// What a person's GitHub account can read, through the app's key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubAccess {
    pub community: bool,
    pub enterprise: bool,
    /// GitHub did not answer (offline, or blocked by the network).
    pub unreachable: bool,
}

/// Odoo source found on the computer (e.g. an odev worktree), by version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct FoundSource {
    pub version: String,
    pub community: PathBuf,
    pub enterprise: Option<PathBuf>,
}

/// Where people keep Odoo checkouts, relative to their home: each child folder is
/// looked at (odev's worktrees first, so they win over other copies).
const SOURCE_PLACES: [&str; 6] = [
    "odev/worktrees",
    "odoo",
    "src",
    "work",
    "projects",
    "Documents",
];

/// A folder the app used for a version that is no longer there (moved or deleted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct BrokenSource {
    pub version: String,
    pub edition: Edition,
    /// Where it was.
    pub path: PathBuf,
}

/// A version on this computer, for the versions list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct VersionInfo {
    pub version: String,
    pub community: SourceState,
    pub enterprise: SourceState,
    /// Unix time in milliseconds of the last update (0 when unknown).
    pub updated: u64,
    /// The version's own files: its worktrees and Python environment.
    pub size_bytes: u64,
    /// Where each edition's files really are (a download or the person's folder).
    pub community_path: Option<PathBuf>,
    pub enterprise_path: Option<PathBuf>,
    /// Odoo's Python packages are installed for this version.
    pub python_ready: bool,
}

/// A branch Odoo publishes ("19.0", "saas-19.2"), for sorting newest first.
fn release_branch(branch: &str) -> Option<OdooVersion> {
    branch
        .parse::<OdooVersion>()
        .ok()
        .filter(|v| v.is_release_branch())
}

fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| dir_size(&e.path()))
        .sum()
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// No access to the repository: GitHub refused the key, or the account cannot read
/// it. Matches what ssh and git print, never a local failure (a missing `ssh`, a
/// folder that cannot be written) that happens to say "not found" or "denied".
fn refused(log: &str) -> bool {
    [
        "Permission denied (publickey",
        "Could not read from remote repository",
        "Repository not found",
        "Authentication failed for",
    ]
    .iter()
    .any(|m| log.contains(m))
}

/// GitHub did not answer within the network time limit.
#[derive(Debug)]
struct GithubTimeout(Duration);

impl std::fmt::Display for GithubTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GitHub did not answer within {} s.", self.0.as_secs())
    }
}

impl std::error::Error for GithubTimeout {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub enum Edition {
    Community,
    Enterprise,
}

impl Edition {
    pub const ALL: [Edition; 2] = [Edition::Community, Edition::Enterprise];

    /// The edition's folder in a version folder, the downloads and the repositories.
    pub fn dir_name(self) -> &'static str {
        match self {
            Edition::Community => "odoo",
            Edition::Enterprise => "enterprise",
        }
    }

    /// Whether `dir` holds this edition's source.
    pub fn is_source(self, dir: &Path) -> bool {
        match self {
            Edition::Community => dir.join("odoo-bin").is_file(),
            Edition::Enterprise => dir.join("web_enterprise").is_dir(),
        }
    }

    /// The file recording the edition's last update. Fixed on disk: existing
    /// downloads are found by it, whatever the variant is called.
    fn stamp_name(self) -> &'static str {
        match self {
            Edition::Community => ".updated-community",
            Edition::Enterprise => ".updated-enterprise",
        }
    }
}

/// Whether a version's source is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub enum SourceState {
    Missing,
    /// `linked`: a folder the person already had, used where it is.
    Ready {
        linked: bool,
    },
}

/// The GitHub account has no access to the repository (or nobody is signed in).
#[derive(Debug)]
pub struct NoAccess;

impl std::fmt::Display for NoAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Your GitHub account has no access to Odoo Enterprise yet.")
    }
}

impl std::error::Error for NoAccess {}

/// The version a source folder holds, from `odoo/release.py`:
/// `version_info = (19, 0, …)` -> "19.0", `('saas~18', 2, …)` -> "saas-18.2".
pub fn release_version(release_py: &str) -> Option<String> {
    let line = release_py
        .lines()
        .find(|l| l.trim_start().starts_with("version_info"))?;
    let inside = line.split_once('(')?.1;
    let mut parts = inside
        .split(',')
        .map(|p| p.trim().trim_matches(['\'', '"']));
    let (major, minor) = (parts.next()?, parts.next()?);
    let major = major.replace("saas~", "saas-");
    Some(format!("{major}.{minor}"))
}

/// Overall percentage from one line of `git clone --progress`: receiving the
/// objects is most of the work, resolving them the rest.
fn clone_percent(line: &str) -> Option<u8> {
    let percent =
        |rest: &str| -> Option<u32> { rest.trim_start().split('%').next()?.trim().parse().ok() };
    if let Some(rest) = line.split("Receiving objects:").nth(1) {
        return Some((percent(rest)? * 90 / 100) as u8);
    }
    if let Some(rest) = line.split("Resolving deltas:").nth(1) {
        return Some((90 + percent(rest)? / 10) as u8);
    }
    None
}

impl Runtime {
    /// Where a version's edition lives: `sources/<version>/odoo` or `/enterprise`.
    pub fn source_path(&self, version: &str, edition: Edition) -> PathBuf {
        self.root
            .join("sources")
            .join(version)
            .join(edition.dir_name())
    }

    pub fn source_state(&self, version: &str, edition: Edition) -> SourceState {
        let path = self.source_path(version, edition);
        if !edition.is_source(&path) {
            return SourceState::Missing;
        }
        SourceState::Ready {
            // A download is a link to the downloads folder too, but it is the app's.
            linked: is_link(&path) && !self.stamp(version, edition).exists(),
        }
    }

    /// A version's size, measured again at most every 10 minutes or after it changed.
    fn remembered_size(&self, version: &str, measure: impl FnOnce() -> u64) -> u64 {
        const FRESH: Duration = Duration::from_secs(600);
        if let Some((size, at)) = self.sizes.lock().unwrap().get(version) {
            if at.elapsed() < FRESH {
                return *size;
            }
        }
        // Measuring walks gigabytes: other threads must not wait for it.
        let size = measure();
        self.sizes
            .lock()
            .unwrap()
            .insert(version.to_string(), (size, Instant::now()));
        size
    }

    /// Forget a version's size: its files changed.
    pub(super) fn forget_size(&self, version: &str) {
        self.sizes.lock().unwrap().remove(version);
    }

    /// Where an edition's files really are, when it is ready.
    pub fn real_source_path(&self, version: &str, edition: Edition) -> Option<PathBuf> {
        if self.source_state(version, edition) == SourceState::Missing {
            return None;
        }
        let path = self.source_path(version, edition);
        Some(fs::read_link(&path).unwrap_or(path))
    }

    /// Where a download of this edition goes: `<downloads>/<version>/odoo|enterprise`.
    fn download_path(&self, version: &str, edition: Edition) -> PathBuf {
        self.downloads_dir.join(version).join(edition.dir_name())
    }

    fn repo_dir(&self, edition: Edition) -> PathBuf {
        self.root
            .join("sources")
            .join("repos")
            .join(edition.dir_name())
    }

    fn git_url(&self, edition: Edition) -> &str {
        match edition {
            Edition::Community => &self.odoo_git_url,
            Edition::Enterprise => ENTERPRISE_GIT_URL,
        }
    }

    fn stamp(&self, version: &str, edition: Edition) -> PathBuf {
        self.root
            .join("sources")
            .join(version)
            .join(edition.stamp_name())
    }

    /// Run git, reporting its progress from stderr; fails with `NoAccess` when GitHub
    /// refuses the key.
    fn git_with_progress(
        &self,
        args: &[&str],
        edition: Edition,
        on_progress: &mut dyn FnMut(u8),
    ) -> Result<()> {
        let mut child = self
            .git()
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("Could not run git. Is it installed?")?;
        let mut stderr = child.stderr.take().expect("piped");
        let (mut log, mut line, mut buf) = (String::new(), String::new(), [0u8; 4096]);
        let mut last = None;
        loop {
            let n = stderr.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            for c in String::from_utf8_lossy(&buf[..n]).chars() {
                // git redraws its progress with \r.
                if c == '\r' || c == '\n' {
                    if let Some(p) = clone_percent(&line).filter(|p| Some(*p) != last) {
                        on_progress(p);
                        last = Some(p);
                    }
                    log.push_str(&line);
                    log.push('\n');
                    line.clear();
                } else {
                    line.push(c);
                }
            }
        }
        log.push_str(&line);
        if child.wait()?.success() {
            return Ok(());
        }
        if refused(&log) {
            return Err(match edition {
                Edition::Enterprise => anyhow::Error::new(NoAccess),
                Edition::Community => anyhow!(
                    "GitHub refused the download: connect your GitHub account in Settings > Odoo versions."
                ),
            });
        }
        bail!("Could not download the Odoo source:\n{}", tail(&log))
    }

    fn git_quiet(&self, args: &[&str]) -> Result<String> {
        let out = self
            .git()
            .args(args)
            .stdin(Stdio::null())
            .output()
            .context("Could not run git. Is it installed?")?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        ensure!(out.status.success(), "git failed:\n{}", tail(&text));
        Ok(text)
    }

    /// Like `git_quiet`, but gives up after the network time limit: listing should
    /// never leave the app waiting on a slow or unreachable GitHub.
    fn git_timed(&self, args: &[&str]) -> Result<String> {
        let mut child = self
            .git()
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Could not run git. Is it installed?")?;
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let reading = std::thread::spawn(move || {
            let (mut a, mut b) = (String::new(), String::new());
            let _ = out.read_to_string(&mut a);
            let _ = err.read_to_string(&mut b);
            a + &b
        });
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if started.elapsed() > self.network_timeout {
                let _ = child.kill();
                let _ = child.wait();
                return Err(GithubTimeout(self.network_timeout).into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let text = reading.join().unwrap_or_default();
        ensure!(status.success(), "git failed:\n{}", tail(&text));
        Ok(text)
    }

    /// Download a version's source, reporting 0..=100 as it goes: the latest commit of
    /// its branch into the edition's shared repository, then a worktree for it.
    pub fn download_source(
        &self,
        version: &str,
        edition: Edition,
        on_progress: &mut dyn FnMut(u8),
    ) -> Result<()> {
        validate_version(version)?;
        if matches!(
            self.source_state(version, edition),
            SourceState::Ready { .. }
        ) {
            on_progress(100);
            return Ok(());
        }
        let repo = self.repo_dir(edition);
        let repo_path = repo.display().to_string();
        if !repo.is_dir() {
            fs::create_dir_all(&repo)?;
            self.git_quiet(&["init", "--bare", "-q", &repo_path])
                .context("Could not prepare the Odoo source folder.")?;
        }
        let refspec = format!("+refs/heads/{version}:refs/heads/{version}");
        self.git_with_progress(
            &[
                "-C",
                &repo_path,
                "fetch",
                "--progress",
                "--depth",
                "1",
                self.git_url(edition),
                &refspec,
            ],
            edition,
            on_progress,
        )?;
        // The files go to the visible downloads folder; the app finds them through
        // a link at its usual place. A worktree left half-made by a stopped download
        // is replaced, but never a folder the person made there.
        let target = self.download_path(version, edition);
        if target.exists() {
            let ours = target.join(".git").is_file()
                || fs::read_dir(&target).is_ok_and(|mut d| d.next().is_none());
            ensure!(
                ours,
                "{} already exists and is not an Odoo download: move it away first.",
                target.display()
            );
            let _ = fs::remove_dir_all(&target);
        }
        let link = self.source_path(version, edition);
        if fs::symlink_metadata(&link).is_ok() {
            if is_link(&link) {
                fs::remove_file(&link)?;
            } else {
                let _ = fs::remove_dir_all(&link);
            }
        }
        let _ = self.git_quiet(&["-C", &repo_path, "worktree", "prune"]);
        fs::create_dir_all(target.parent().expect("download path has a parent"))?;
        let branch = format!("refs/heads/{version}");
        self.git_quiet(&[
            "-C",
            &repo_path,
            "worktree",
            "add",
            "--detach",
            "--force",
            &target.display().to_string(),
            &branch,
        ])
        .context("Could not set up the Odoo source.")?;
        fs::create_dir_all(link.parent().expect("source path has a parent"))?;
        std::os::unix::fs::symlink(&target, &link).context("Could not link the download.")?;
        fs::write(self.stamp(version, edition), now_ms().to_string())?;
        self.forget_size(version);
        on_progress(100);
        Ok(())
    }

    /// The versions Odoo publishes (17.0 and newer, stable and SaaS), newest first.
    pub fn available_versions(&self) -> Result<Vec<String>> {
        let out = self
            .git_timed(&["ls-remote", "--heads", self.git_url(Edition::Community)])
            .context("Could not get the list of Odoo versions from GitHub.")?;
        let mut versions: Vec<OdooVersion> = out
            .lines()
            .filter_map(|l| l.split_whitespace().nth(1)?.strip_prefix("refs/heads/"))
            .filter_map(release_branch)
            .filter(|v| v.major() >= OLDEST_MAJOR)
            .collect();
        versions.sort_by_key(|v| std::cmp::Reverse(*v));
        versions.dedup();
        Ok(versions.iter().map(ToString::to_string).collect())
    }

    /// The version Odoo Online runs: the newest SaaS release.
    pub fn latest_saas(&self) -> Result<String> {
        self.available_versions()?
            .into_iter()
            .find(|v| v.parse::<OdooVersion>().is_ok_and(OdooVersion::is_saas))
            .context("Odoo publishes no SaaS version right now.")
    }

    /// Can this computer read Odoo's repositories with the app's key?
    pub fn github_access(&self) -> GithubAccess {
        let check =
            |edition| self.git_timed(&["ls-remote", "--heads", self.git_url(edition), "HEAD"]);
        let community = check(Edition::Community);
        let unreachable = community.as_ref().is_err_and(|e| e.is::<GithubTimeout>());
        GithubAccess {
            community: community.is_ok(),
            // No need to wait twice for a GitHub that does not answer.
            enterprise: !unreachable && check(Edition::Enterprise).is_ok(),
            unreachable,
        }
    }

    /// Whether an Odoo of this version is running right now. An unreadable server
    /// list counts as running: its sources must not change under a live server.
    fn version_running(&self, version: &str) -> bool {
        let Ok(state) = self.load_state() else {
            return true;
        };
        let catalog = self.load_catalog();
        state.servers.iter().any(|(db, entry)| {
            let db_version = catalog
                .get(db)
                .map_or_else(|| DbName::parse(db).version, |info| info.version.clone());
            db_version == version && is_alive(entry.pid) && answers(entry.port)
        })
    }

    /// Update the version's source when its last update is older than `max_age`
    /// (Odoo fixes its branches every week). Never while it runs, never a folder
    /// the person linked. Returns whether anything was updated.
    pub fn update_if_stale(&self, version: &str, max_age: Duration) -> Result<bool> {
        validate_version(version)?;
        if self.version_running(version) {
            return Ok(false);
        }
        let mut updated = false;
        for edition in Edition::ALL {
            if self.source_state(version, edition) != (SourceState::Ready { linked: false }) {
                continue;
            }
            let last: u64 = fs::read_to_string(self.stamp(version, edition))
                .ok()
                .and_then(|t| t.trim().parse().ok())
                .unwrap_or(0);
            if now_ms().saturating_sub(last) < max_age.as_millis() as u64 {
                continue;
            }
            let path = self.source_path(version, edition).display().to_string();
            self.git_with_progress(
                &[
                    "-C",
                    &path,
                    "fetch",
                    "--depth",
                    "1",
                    self.git_url(edition),
                    version,
                ],
                edition,
                &mut |_| {},
            )?;
            self.git_quiet(&["-C", &path, "reset", "--hard", "-q", "FETCH_HEAD"])?;
            fs::write(self.stamp(version, edition), now_ms().to_string())?;
            self.forget_size(version);
            updated = true;
        }
        Ok(updated)
    }

    /// The Odoo source in a folder someone picked: an odev-style folder holding `odoo`
    /// (and `enterprise`), or the `odoo` checkout itself (Enterprise next to it).
    pub fn source_at(&self, dir: &Path) -> Option<FoundSource> {
        let (community, enterprise) = if Edition::Community.is_source(&dir.join("odoo")) {
            (dir.join("odoo"), dir.join("enterprise"))
        } else if Edition::Community.is_source(dir) {
            (dir.to_path_buf(), dir.parent()?.join("enterprise"))
        } else {
            return None;
        };
        let version =
            release_version(&fs::read_to_string(community.join("odoo/release.py")).ok()?)?;
        Some(FoundSource {
            version,
            community,
            enterprise: Edition::Enterprise
                .is_source(&enterprise)
                .then_some(enterprise),
        })
    }

    /// Odoo source already on the computer, newest version first: folders holding an
    /// `odoo` checkout (with `odoo-bin`) and, when there, an `enterprise` one next to it.
    pub fn find_sources(&self, home: &Path) -> Vec<FoundSource> {
        let mut found: Vec<FoundSource> = Vec::new();
        for place in SOURCE_PLACES {
            let Ok(entries) = fs::read_dir(home.join(place)) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            dirs.sort();
            for dir in dirs {
                // Only odev-style folders (holding an `odoo` checkout) count here.
                let Some(source) = Edition::Community
                    .is_source(&dir.join("odoo"))
                    .then(|| self.source_at(&dir))
                    .flatten()
                else {
                    continue;
                };
                if release_branch(&source.version).is_none_or(|v| v.major() < OLDEST_MAJOR)
                    || found.iter().any(|f| f.version == source.version)
                {
                    continue;
                }
                found.push(source);
            }
        }
        found.sort_by_key(|f| std::cmp::Reverse(release_branch(&f.version)));
        found
    }

    /// Use the Odoo source found on the computer where it is (nothing downloaded,
    /// the folders never changed); returns the versions newly made available.
    pub fn use_found_sources(&self, home: &Path) -> Result<Vec<String>> {
        let mut used = Vec::new();
        for f in self.find_sources(home) {
            let mut linked = false;
            if self.source_state(&f.version, Edition::Community) == SourceState::Missing {
                self.use_folder(&f.version, Edition::Community, &f.community)?;
                linked = true;
            }
            if let Some(ee) = &f.enterprise {
                if self.source_state(&f.version, Edition::Enterprise) == SourceState::Missing {
                    self.use_folder(&f.version, Edition::Enterprise, ee)?;
                    linked = true;
                }
            }
            if linked {
                used.push(f.version);
            }
        }
        Ok(used)
    }

    /// Folders the app used that are no longer there: their version silently
    /// disappeared otherwise.
    pub fn broken_sources(&self) -> Vec<BrokenSource> {
        let mut broken: Vec<BrokenSource> = fs::read_dir(self.root.join("sources"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let version = e.file_name().to_string_lossy().into_owned();
                validate_version(&version).ok().map(|_| version)
            })
            .flat_map(|version| {
                Edition::ALL
                    .into_iter()
                    .map(move |edition| (version.clone(), edition))
            })
            .filter_map(|(version, edition)| {
                let link = self.source_path(&version, edition);
                let target = fs::read_link(&link).ok()?;
                (!target.exists()).then_some(BrokenSource {
                    version,
                    edition,
                    path: target,
                })
            })
            .collect();
        broken.sort_by(|a, b| (&a.version, a.edition as u8).cmp(&(&b.version, b.edition as u8)));
        broken
    }

    /// Stop using a folder for a version's edition (its files are not touched).
    ///
    /// # Errors
    /// The link could not be removed.
    pub fn forget_source(&self, version: &str, edition: Edition) -> Result<()> {
        validate_version(version)?;
        let link = self.source_path(version, edition);
        if is_link(&link) {
            fs::remove_file(&link)?;
        }
        let _ = fs::remove_file(self.stamp(version, edition));
        let _ = fs::remove_dir(self.root.join("sources").join(version));
        self.forget_size(version);
        Ok(())
    }

    /// Versions Odoo can run from right now (their Community source is here), newest
    /// first.
    pub fn ready_versions(&self) -> Vec<String> {
        self.downloaded_versions()
            .into_iter()
            .filter(|v| v.community != SourceState::Missing)
            .map(|v| v.version)
            .collect()
    }

    /// Odoo source found in the person's folders that the app does not use yet: a
    /// version not here, or its Enterprise when only Community is used.
    pub fn unused_sources(&self, home: &Path) -> Vec<FoundSource> {
        let ready = self.ready_versions();
        self.find_sources(home)
            .into_iter()
            .filter(|f| {
                !ready.contains(&f.version)
                    || (f.enterprise.is_some()
                        && self.source_state(&f.version, Edition::Enterprise)
                            == SourceState::Missing)
            })
            .collect()
    }

    /// Use the Odoo source in a folder the person picked (Community, and Enterprise
    /// when next to it). Returns its version.
    ///
    /// # Errors
    /// The folder holds no Odoo source, or it cannot be used.
    pub fn use_source_at(&self, dir: &Path) -> Result<String> {
        let found = self.source_at(dir).with_context(|| {
            format!(
                "{} has no Odoo source: pick the folder with odoo-bin, or the one holding the odoo folder.",
                dir.display()
            )
        })?;
        self.use_folder(&found.version, Edition::Community, &found.community)?;
        if let Some(enterprise) = &found.enterprise {
            self.use_folder(&found.version, Edition::Enterprise, enterprise)?;
        }
        Ok(found.version)
    }

    /// Download an edition; after Community, prepare Odoo's Python packages too, so
    /// the first spec is fast. `progress` gets 0..=100, then `None` while preparing.
    ///
    /// # Errors
    /// The download or the Python packages failed (`NoAccess` without GitHub access).
    pub fn download_and_prepare(
        &self,
        version: &str,
        edition: Edition,
        progress: &mut dyn FnMut(Option<u8>),
    ) -> Result<()> {
        self.download_source(version, edition, &mut |p| progress(Some(p)))?;
        if edition == Edition::Community {
            progress(None);
            self.ensure_venv(version)?;
        }
        Ok(())
    }

    /// Bring every version older than `max_age` up to date. Returns the versions that
    /// could not be updated, with why.
    pub fn update_stale_versions(&self, max_age: Duration) -> Vec<(String, anyhow::Error)> {
        self.downloaded_versions()
            .into_iter()
            .filter_map(|v| {
                self.update_if_stale(&v.version, max_age)
                    .err()
                    .map(|e| (v.version, e))
            })
            .collect()
    }

    /// The versions on this computer.
    pub fn downloaded_versions(&self) -> Vec<VersionInfo> {
        let mut list: Vec<VersionInfo> = fs::read_dir(self.root.join("sources"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let version = e.file_name().to_string_lossy().into_owned();
                validate_version(&version).ok()?;
                let community = self.source_state(&version, Edition::Community);
                let enterprise = self.source_state(&version, Edition::Enterprise);
                (community != SourceState::Missing || enterprise != SourceState::Missing).then(
                    || {
                        let updated = Edition::ALL
                            .iter()
                            .filter_map(|ed| fs::read_to_string(self.stamp(&version, *ed)).ok())
                            .filter_map(|t| t.trim().parse().ok())
                            .max()
                            .unwrap_or(0);
                        let community_path = self.real_source_path(&version, Edition::Community);
                        let enterprise_path = self.real_source_path(&version, Edition::Enterprise);
                        // Only the app's own files count, not a folder the person linked.
                        let own = |path: &Option<PathBuf>, state: &SourceState| match state {
                            SourceState::Ready { linked: false } => {
                                path.as_deref().map_or(0, dir_size)
                            }
                            _ => 0,
                        };
                        let size_bytes = self.remembered_size(&version, || {
                            own(&community_path, &community)
                                + own(&enterprise_path, &enterprise)
                                + dir_size(&self.venv_dir(&version))
                        });
                        VersionInfo {
                            version: version.clone(),
                            community,
                            enterprise,
                            updated,
                            size_bytes,
                            community_path,
                            enterprise_path,
                            python_ready: self.python_ready(&version),
                        }
                    },
                )
            })
            .collect();
        list.sort_by_key(|v| std::cmp::Reverse(release_branch(&v.version)));
        list
    }

    /// Remove a version's files and Python environment (databases stay; they need
    /// the version again to run). A folder the person linked is only unlinked.
    pub fn remove_version(&self, version: &str) -> Result<()> {
        validate_version(version)?;
        ensure!(
            !self.version_running(version),
            "Odoo {version} is running: stop its databases first."
        );
        for edition in Edition::ALL {
            let path = self.source_path(version, edition);
            let downloaded = self.stamp(version, edition).exists();
            if is_link(&path) && downloaded {
                // A download: free its files in the downloads folder, then the link.
                let real = fs::read_link(&path)?;
                let repo = self.repo_dir(edition).display().to_string();
                let _ = self.git_quiet(&[
                    "-C",
                    &repo,
                    "worktree",
                    "remove",
                    "--force",
                    &real.display().to_string(),
                ]);
                let _ = fs::remove_dir_all(&real);
                fs::remove_file(&path)?;
                if let Some(parent) = real.parent() {
                    let _ = fs::remove_dir(parent);
                }
            } else if is_link(&path) {
                fs::remove_file(&path)?;
            } else if path.exists() {
                let repo = self.repo_dir(edition).display().to_string();
                let _ = self.git_quiet(&[
                    "-C",
                    &repo,
                    "worktree",
                    "remove",
                    "--force",
                    &path.display().to_string(),
                ]);
                let _ = fs::remove_dir_all(&path);
            }
            let _ = fs::remove_file(self.stamp(version, edition));
        }
        let _ = fs::remove_dir(self.root.join("sources").join(version));
        let _ = fs::remove_dir_all(self.venv_dir(version));
        self.forget_size(version);
        Ok(())
    }

    /// Use a folder the person already has, after checking it is the right thing.
    pub fn use_folder(&self, version: &str, edition: Edition, folder: &Path) -> Result<()> {
        validate_version(version)?;
        match edition {
            Edition::Community => {
                let release = fs::read_to_string(folder.join("odoo/release.py")).ok();
                ensure!(
                    edition.is_source(folder) && release.is_some(),
                    "{} is not an Odoo source folder (it has no odoo-bin).",
                    folder.display()
                );
                let found = release.as_deref().and_then(release_version);
                ensure!(
                    found.as_deref() == Some(version),
                    "{} is Odoo {}, not {version}.",
                    folder.display(),
                    found.as_deref().unwrap_or("of an unknown version")
                );
            }
            Edition::Enterprise => ensure!(
                edition.is_source(folder),
                "{} is not an Odoo Enterprise folder (it has no web_enterprise).",
                folder.display()
            ),
        }
        let target = self.source_path(version, edition);
        if let Ok(meta) = fs::symlink_metadata(&target) {
            ensure!(
                meta.file_type().is_symlink(),
                "Odoo {version} is already downloaded in the app; it does not need another folder."
            );
            fs::remove_file(&target)?;
        }
        fs::create_dir_all(target.parent().expect("source path has a parent"))?;
        self.forget_size(version);
        std::os::unix::fs::symlink(folder, &target).context("Could not use that folder.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_stamps_keep_their_file_names() {
        // Existing downloads are recognised by these names: they must never change.
        assert_eq!(Edition::Community.stamp_name(), ".updated-community");
        assert_eq!(Edition::Enterprise.stamp_name(), ".updated-enterprise");
    }

    #[test]
    fn only_git_refusals_count_as_no_access() {
        for log in [
            "git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.",
            "ERROR: Repository not found.\nfatal: Could not read from remote repository.",
            "remote: Repository not found.\nfatal: Authentication failed for 'https://github.com/odoo/enterprise.git/'",
        ] {
            assert!(refused(log), "{log}");
        }
        for log in [
            "fatal: couldn't find remote ref refs/heads/16.5",
            "ssh: Could not resolve hostname github.com: Name or service not known",
            "sh: 1: ssh: not found\nfatal: unable to fork",
            "fatal: could not create leading directories of '/x/odoo': Permission denied",
        ] {
            assert!(!refused(log), "{log}");
        }
    }

    #[test]
    fn progress_covers_receiving_then_resolving() {
        assert_eq!(clone_percent("Receiving objects:  50% (5/10)"), Some(45));
        assert_eq!(
            clone_percent("Receiving objects: 100% (10/10), 4 MiB"),
            Some(90)
        );
        assert_eq!(
            clone_percent("Resolving deltas: 100% (3/3), done."),
            Some(100)
        );
        assert_eq!(clone_percent("Cloning into 'x'..."), None);
    }
}
