//! What the app installed on each project database: the stamp of every module
//! when it was installed or updated, and why a module could not be. Odoo only
//! says what is installed; this tells "changed since" and "no longer in the
//! project" apart.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::fsutil::write_atomic;
use crate::project_context;
use crate::workspace::Workspace;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct InstallRecord {
    /// Module → its stamp when last installed or updated.
    #[serde(default)]
    pub installed: BTreeMap<String, String>,
    /// Module → what Odoo said when it could not install or update it.
    #[serde(default)]
    pub failed: BTreeMap<String, String>,
}

impl InstallRecord {
    pub fn load(ws: &Workspace, project: &str, database: &str) -> Result<Self> {
        let file = path(ws, project, database)?;
        Ok(fs::read_to_string(file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default())
    }

    pub fn save(&self, ws: &Workspace, project: &str, database: &str) -> Result<()> {
        let file = path(ws, project, database)?;
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        write_atomic(&file, serde_json::to_string_pretty(self)?.as_bytes())
    }

    pub fn done(&mut self, module: &str, stamp: &str) {
        self.installed.insert(module.into(), stamp.into());
        self.failed.remove(module);
    }

    pub fn failed(&mut self, module: &str, message: &str) {
        self.failed.insert(module.into(), message.into());
    }
}

fn path(ws: &Workspace, project: &str, database: &str) -> Result<PathBuf> {
    Ok(project_context::dir(ws, project)?
        .join("databases")
        .join(format!("{database}.json")))
}
