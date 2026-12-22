//! Projects and sessions on disk:
//!
//! ```text
//! <root>/<Project>/<session-id>/
//!     session.json  spec.excalidraw  transcript.jsonl  screenshots/
//! ```
//! Session folders are named by id so renaming a session never moves files.
//!
//! A session's folder never moves either, as the assistants find a conversation
//! again by the folder it ran in. So sessions without a project live in
//! `<root>/.sessions/`, and moving a session to another project only writes the
//! project's name in its `project` file. A deleted project whose folder still
//! holds sessions moved elsewhere keeps the folder, marked `.removed`.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use odoo_runtime::version::OdooVersion;

use crate::fsutil::write_atomic;
use crate::providers::Provider;
use crate::transcript::TranscriptEntry;

const META: &str = "session.json";
const SCENE: &str = "spec.excalidraw";
const TRANSCRIPT: &str = "transcript.jsonl";
const SCREENSHOTS: &str = "screenshots";
/// Where sessions without a project are created.
const LOOSE: &str = ".sessions";
/// In a session folder: the project it belongs to ("" = none), when it was moved.
const MEMBER: &str = "project";
/// In a project folder: the project was deleted (its folder only holds others' sessions).
const REMOVED: &str = ".removed";
const PINNED: &str = ".pinned";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SessionMeta {
    pub id: String,
    pub title: String,
    pub provider: Provider,
    /// Unix time in milliseconds.
    pub created_at: u64,
    pub updated_at: u64,
    /// True once the AI CLI has a conversation for this session (later turns resume it).
    pub started: bool,
    /// The provider's own conversation id, for CLIs that pick it themselves (Antigravity).
    #[serde(default)]
    pub conversation_id: Option<String>,
    /// The local Odoo database the session's screenshots use (`None` = Auto, not
    /// chosen yet). Kept in its own file, which the screenshot tool also writes.
    #[serde(default, skip_deserializing)]
    pub database: Option<String>,
    /// Where the client's Odoo runs; `None` until chosen. The AI is told it with
    /// every message.
    #[serde(default)]
    pub hosting: Option<Hosting>,
    /// The client's Odoo version: an Odoo branch, e.g. "19.0" or "saas-19.2".
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pinned: Option<bool>,
    /// What the AI may do on the session's Odoo database.
    #[serde(default)]
    pub access: Access,
    /// The conversations of the other AIs this session used, to resume one when
    /// the session switches back to it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(skip)]
    pub paused: BTreeMap<Provider, PausedConversation>,
}

/// An AI's conversation in a session while another AI answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PausedConversation {
    pub started: bool,
    pub conversation_id: Option<String>,
    /// How many transcript entries it had seen when the session left it.
    pub seen: usize,
}

/// What the AI may do on a session's database. The AI's Odoo tools read it from
/// `session.json` on every call and refuse what it does not allow, whatever the
/// AI says it was told.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Access {
    /// Install the apps it needs, but change no records: it asks first.
    AskFirst,
    /// Install apps and make sample records for screens in a given state.
    #[default]
    Auto,
    /// Read screens and source only; never set up or change a database.
    ReadOnly,
}

impl Access {
    /// Read the access of the session in `session_dir`; Auto when it is not set.
    pub fn of_session(session_dir: &Path) -> Access {
        fs::read_to_string(session_dir.join("session.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| serde_json::from_value(v["access"].clone()).ok())
            .unwrap_or_default()
    }
}

/// Where a client's Odoo runs. Stored in `session.json` as "online" or "sh".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Hosting {
    /// Odoo Online (SaaS).
    Online,
    /// Odoo.sh.
    Sh,
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct ProjectInfo {
    pub name: String,
    /// Pinned at the top of the sidebar.
    #[ts(optional)]
    pub pinned: Option<bool>,
    /// Most recently updated first.
    pub sessions: Vec<SessionMeta>,
}

#[derive(Clone)]
pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `~/OdooSpecs`
    pub fn default_root() -> PathBuf {
        dirs::home_dir().unwrap_or_default().join("OdooSpecs")
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// All projects sorted by name, after the sessions without a project (named "",
    /// only when there are some); creates the root folder on first use.
    pub fn list(&self) -> Result<Vec<ProjectInfo>> {
        fs::create_dir_all(&self.root)
            .with_context(|| format!("creating {}", self.root.display()))?;
        let mut projects: Vec<ProjectInfo> = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_dir()
                && validate_name(&name).is_ok()
                && !entry.path().join(REMOVED).exists()
            {
                projects.push(ProjectInfo {
                    pinned: entry.path().join(PINNED).exists().then_some(true),
                    name,
                    sessions: vec![],
                });
            }
        }
        projects.sort_by_key(|p| p.name.to_lowercase());
        let mut loose = Vec::new();
        for (dir, project) in self.session_folders()? {
            let Ok(meta) = read_meta(&dir) else { continue };
            match projects.iter_mut().find(|p| p.name == project) {
                Some(p) => p.sessions.push(meta),
                None => loose.push(meta),
            }
        }
        for p in &mut projects {
            p.sessions.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        }
        if !loose.is_empty() {
            loose.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
            projects.insert(
                0,
                ProjectInfo {
                    pinned: None,
                    name: String::new(),
                    sessions: loose,
                },
            );
        }
        Ok(projects)
    }

    /// Every session folder, with the project it belongs to ("" = none).
    fn session_folders(&self) -> Result<Vec<(PathBuf, String)>> {
        let mut found = Vec::new();
        for folder in fs::read_dir(&self.root)? {
            let folder = folder?;
            if !folder.file_type()?.is_dir() {
                continue;
            }
            let folder_name = folder.file_name().to_string_lossy().into_owned();
            for entry in fs::read_dir(folder.path())? {
                let dir = entry?.path();
                if dir.join(META).is_file() {
                    let project = member_of(&dir, &folder_name);
                    found.push((dir, project));
                }
            }
        }
        Ok(found)
    }

    /// Pin a session at the top of the sidebar, or unpin it. Not a change to the
    /// session: its place among the recent ones stays.
    pub fn pin_session(&self, id: &str, pinned: bool) -> Result<()> {
        let dir = self.session_dir(id)?;
        let mut meta = read_meta(&dir)?;
        meta.pinned = pinned.then_some(true);
        write_meta(&dir, &meta)
    }

    pub fn pin_project(&self, project: &str, pinned: bool) -> Result<()> {
        let mark = self.project_dir(project)?.join(PINNED);
        if pinned {
            write_atomic(&mark, b"")
        } else if mark.exists() {
            fs::remove_file(&mark).context("unpinning the project")
        } else {
            Ok(())
        }
    }

    /// Put a session in another project ("" = none). Its folder stays where it is.
    ///
    /// # Errors
    /// Unknown session or project.
    pub fn move_session(&self, id: &str, project: &str) -> Result<()> {
        let dir = self.session_dir(id)?;
        let project = project.trim();
        if !project.is_empty() {
            self.project_dir(project)?;
        }
        write_atomic(&dir.join(MEMBER), project.as_bytes())
    }

    /// Delete a project with its sessions. Sessions moved out of it are kept.
    ///
    /// The project is marked removed first, so a failure part way never leaves a
    /// half-deleted project in the list; every session that can be deleted is.
    ///
    /// # Errors
    /// Unknown project, or the files that could not be deleted.
    pub fn delete_project(&self, project: &str) -> Result<()> {
        let dir = self.project_dir(project)?;
        write_atomic(&dir.join(REMOVED), b"")?;
        let mut left = Vec::new();
        for (session, member) in self.session_folders()? {
            if member == project.trim() {
                if let Err(e) = fs::remove_dir_all(&session) {
                    left.push(format!("{}: {e}", session.display()));
                }
            }
        }
        match fs::remove_file(dir.join(PINNED)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                left.push(format!("{}: {e}", dir.join(PINNED).display()));
            }
            _ => {}
        }
        let others = fs::read_dir(&dir)?
            .filter_map(Result::ok)
            .any(|e| e.path().join(META).is_file());
        if !others {
            fs::remove_dir_all(&dir).with_context(|| format!("deleting {}", dir.display()))?;
        }
        ensure!(
            left.is_empty(),
            "The project was deleted, but some files could not be: {}",
            left.join("; ")
        );
        Ok(())
    }

    pub fn create_project(&self, name: &str) -> Result<()> {
        let name = validate_name(name)?;
        let dir = self.root.join(name);
        if dir.join(REMOVED).exists() {
            return fs::remove_file(dir.join(REMOVED)).context("restoring the project");
        }
        ensure!(!dir.exists(), "A project named \"{name}\" already exists.");
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))
    }

    /// Rename a project, keeping its sessions, files and databases: sessions in
    /// its folder move with it, and those moved in from elsewhere follow.
    ///
    /// # Errors
    /// Unknown project, an invalid name, or one already taken.
    pub fn rename_project(&self, project: &str, new_name: &str) -> Result<()> {
        let dir = self.project_dir(project)?;
        let new_name = validate_name(new_name)?;
        if new_name == project.trim() {
            return Ok(());
        }
        let target = self.root.join(new_name);
        ensure!(
            !target.exists(),
            "A project named \"{new_name}\" already exists."
        );
        let members: Vec<PathBuf> = self
            .session_folders()?
            .into_iter()
            .filter(|(session, member)| member == project.trim() && session.join(MEMBER).is_file())
            .map(|(session, _)| session)
            .collect();
        fs::rename(&dir, &target).with_context(|| format!("renaming {}", dir.display()))?;
        for session in members {
            // Sessions inside the renamed folder moved with it.
            let session = match session.strip_prefix(&dir) {
                Ok(rest) => target.join(rest),
                Err(_) => session,
            };
            write_atomic(&session.join(MEMBER), new_name.as_bytes())?;
        }
        Ok(())
    }

    pub fn create_session(
        &self,
        project: &str,
        title: &str,
        provider: Provider,
    ) -> Result<SessionMeta> {
        let project_dir = if project.trim().is_empty() {
            self.root.join(LOOSE)
        } else {
            self.project_dir(project)?
        };
        let now = now_ms();
        let latest = self.latest_target(project);
        let meta = SessionMeta {
            id: Uuid::new_v4().to_string(),
            title: validate_title(title)?,
            provider,
            created_at: now,
            updated_at: now,
            started: false,
            conversation_id: None,
            database: None,
            // Like the client's latest session: a client that moved hosting moves
            // every new session with it, while older specs keep theirs.
            hosting: latest.as_ref().and_then(|m| m.hosting),
            version: latest.and_then(|m| m.version),
            pinned: None,
            access: Access::default(),
            paused: BTreeMap::new(),
        };
        let dir = project_dir.join(&meta.id);
        fs::create_dir_all(dir.join(SCREENSHOTS))?;
        write_atomic(&dir.join(SCENE), empty_scene().as_bytes())?;
        write_meta(&dir, &meta)?;
        Ok(meta)
    }

    pub fn session(&self, id: &str) -> Result<SessionMeta> {
        read_meta(&self.session_dir(id)?)
    }

    /// Folder of an existing session, found by its id (a session moved to another
    /// project keeps its folder). Rejects ids that could escape the root.
    pub fn session_dir(&self, id: &str) -> Result<PathBuf> {
        let id = Uuid::parse_str(id)
            .context("Invalid session id.")?
            .to_string();
        for folder in fs::read_dir(&self.root).context("This session no longer exists.")? {
            let dir = folder?.path().join(&id);
            if dir.join(META).is_file() {
                return Ok(dir);
            }
        }
        bail!("This session no longer exists.")
    }

    /// The project a session belongs to ("" = none), wherever its folder is.
    pub fn project_of(&self, id: &str) -> Result<String> {
        let dir = self.session_dir(id)?;
        let folder = dir
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(member_of(&dir, &folder))
    }

    pub fn rename_session(&self, id: &str, title: &str) -> Result<SessionMeta> {
        let title = validate_title(title)?;
        self.update_meta(id, |m| m.title = title)
    }

    pub fn delete_session(&self, id: &str) -> Result<()> {
        let dir = self.session_dir(id)?;
        fs::remove_dir_all(&dir).with_context(|| format!("deleting {}", dir.display()))
    }

    /// Record that the AI conversation exists, and bump `updated_at`.
    pub fn mark_started(&self, id: &str) -> Result<SessionMeta> {
        self.update_meta(id, |m| m.started = true)
    }

    /// Tie the session to the provider answering its first message.
    pub fn set_provider(&self, id: &str, provider: Provider) -> Result<SessionMeta> {
        self.update_meta(id, |m| m.provider = provider)
    }

    /// Let another AI answer the session from now on. The current AI's
    /// conversation is kept to resume later; `seen` is the transcript length it
    /// saw. Returns the meta and how many transcript entries the new AI has
    /// already seen (0 when it never answered this session).
    pub fn switch_provider(
        &self,
        id: &str,
        to: Provider,
        seen: usize,
    ) -> Result<(SessionMeta, usize)> {
        let mut since = 0;
        let meta = self.update_meta(id, |m| {
            if m.provider == to {
                return;
            }
            let left = PausedConversation {
                started: m.started,
                conversation_id: m.conversation_id.take(),
                seen,
            };
            m.paused.insert(m.provider, left);
            let back = m.paused.remove(&to);
            since = back.as_ref().map_or(0, |b| b.seen);
            m.started = back.as_ref().is_some_and(|b| b.started);
            m.conversation_id = back.and_then(|b| b.conversation_id);
            m.provider = to;
        })?;
        Ok((meta, since))
    }

    /// Remember the provider's conversation id, so later turns can resume it.
    pub fn set_conversation_id(&self, id: &str, conversation_id: &str) -> Result<SessionMeta> {
        self.update_meta(id, |m| {
            m.conversation_id = Some(conversation_id.to_string());
        })
    }

    pub fn set_hosting(&self, id: &str, hosting: Option<Hosting>) -> Result<SessionMeta> {
        self.update_meta(id, |m| m.hosting = hosting)
    }

    pub fn set_access(&self, id: &str, access: Access) -> Result<SessionMeta> {
        self.update_meta(id, |m| m.access = access)
    }

    pub fn set_version(&self, id: &str, version: Option<&str>) -> Result<SessionMeta> {
        if let Some(v) = version {
            v.parse::<OdooVersion>()?;
        }
        self.update_meta(id, |m| m.version = version.map(String::from))
    }

    /// The project's most recently changed session that has a hosting: new sessions
    /// start with its hosting and version.
    fn latest_target(&self, project: &str) -> Option<SessionMeta> {
        if project.trim().is_empty() {
            return None;
        }
        self.list()
            .ok()?
            .into_iter()
            .find(|p| p.name == project.trim())?
            .sessions
            .into_iter()
            .filter(|m| m.hosting.is_some())
            .max_by_key(|m| (m.updated_at, m.created_at))
    }

    /// Choose the database for the session's screenshots (`None` = Auto).
    pub fn set_database(&self, id: &str, database: Option<&str>) -> Result<()> {
        odoo_runtime::runtime::set_session_database(&self.session_dir(id)?, database)
    }

    pub fn read_scene(&self, id: &str) -> Result<String> {
        let path = self.session_dir(id)?.join(SCENE);
        fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
    }

    /// Replace the diagram. Must be a valid `.excalidraw` document.
    pub fn write_scene(&self, id: &str, json: &str) -> Result<()> {
        let v: Value = serde_json::from_str(json).context("The diagram is not valid JSON.")?;
        ensure!(
            v["type"] == "excalidraw",
            "The diagram is not an Excalidraw document."
        );
        write_atomic(&self.session_dir(id)?.join(SCENE), json.as_bytes())
    }

    pub fn append_transcript(&self, id: &str, entries: &[TranscriptEntry]) -> Result<()> {
        let mut buf = String::new();
        for e in entries {
            buf.push_str(&serde_json::to_string(e)?);
            buf.push('\n');
        }
        let path = self.session_dir(id)?.join(TRANSCRIPT);
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        file.write_all(buf.as_bytes())
            .with_context(|| format!("writing {}", path.display()))
    }

    /// Unreadable lines are skipped so one bad line never hides a whole chat.
    pub fn read_transcript(&self, id: &str) -> Result<Vec<TranscriptEntry>> {
        let path = self.session_dir(id)?.join(TRANSCRIPT);
        if !path.exists() {
            return Ok(vec![]);
        }
        Ok(fs::read_to_string(&path)?
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect())
    }

    pub(crate) fn project_dir(&self, project: &str) -> Result<PathBuf> {
        if let Some(database) = project.strip_prefix(DATABASE_OWNER) {
            // A database outside projects keeps its customizations like a
            // project would, in a hidden folder that is never listed.
            let dir = self.root.join(".databases").join(validate_name(database)?);
            fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
            return Ok(dir);
        }
        let dir = self.root.join(validate_name(project)?);
        if !dir.is_dir() || dir.join(REMOVED).exists() {
            bail!("The project \"{project}\" does not exist.");
        }
        Ok(dir)
    }

    fn update_meta(&self, id: &str, change: impl FnOnce(&mut SessionMeta)) -> Result<SessionMeta> {
        let dir = self.session_dir(id)?;
        let mut meta = read_meta(&dir)?;
        change(&mut meta);
        meta.updated_at = now_ms().max(meta.updated_at + 1);
        write_meta(&dir, &meta)?;
        Ok(meta)
    }
}

/// The project of the session in `dir`, inside the folder named `folder`.
fn member_of(dir: &Path, folder: &str) -> String {
    match fs::read_to_string(dir.join(MEMBER)) {
        Ok(project) => project.trim().to_string(),
        Err(_) if folder == LOOSE => String::new(),
        Err(_) => folder.to_string(),
    }
}

/// Project names become folder names: keep them to one safe path component.
/// Prefix of the owner name under which a database outside projects keeps its
/// client modules and Studio customizations.
pub const DATABASE_OWNER: &str = ".databases/";

fn validate_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(!name.is_empty(), "The name cannot be empty.");
    ensure!(!name.starts_with('.'), "The name cannot start with a dot.");
    ensure!(
        !name.contains(['/', '\\', '\0']),
        "The name cannot contain / or \\."
    );
    Ok(name)
}

fn validate_title(title: &str) -> Result<String> {
    let title = title.trim();
    ensure!(!title.is_empty(), "The title cannot be empty.");
    Ok(title.to_string())
}

fn read_meta(dir: &Path) -> Result<SessionMeta> {
    let path = dir.join(META);
    let raw = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let mut meta: SessionMeta =
        serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))?;
    meta.database = odoo_runtime::runtime::session_database(dir);
    Ok(meta)
}

fn write_meta(dir: &Path, meta: &SessionMeta) -> Result<()> {
    write_atomic(
        &dir.join(META),
        serde_json::to_string_pretty(meta)?.as_bytes(),
    )
}

fn empty_scene() -> String {
    json!({
        "type": "excalidraw",
        "version": 2,
        "source": "odoo-dev-specs",
        "elements": [],
        "appState": { "viewBackgroundColor": "#ffffff" },
        "files": {}
    })
    .to_string()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
