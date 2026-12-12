//! User settings, stored as one small JSON file. Unknown or missing fields fall
//! back to defaults, so an older or hand-edited file never breaks the app.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::fsutil::write_atomic;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub enum Provider {
    #[default]
    Claude,
    /// Google's Antigravity CLI (`agy`).
    Antigravity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct Settings {
    /// AI assistant used for new sessions.
    pub provider: Provider,
    /// Odoo version used for screenshots when the user does not name one.
    pub default_version: String,
    /// Create screenshot databases with Odoo demo data (realistic records).
    pub demo_data: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: Provider::Claude,
            default_version: "19.0".into(),
            demo_data: true,
        }
    }
}

/// The settings file: `<config>/odoo-dev-specs/settings.json`.
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_default()
            .join("odoo-dev-specs")
            .join("settings.json")
    }

    /// Load the settings, or the defaults when the file is missing or unreadable.
    /// A file that cannot be parsed is moved to `settings.json.bad` first, so the
    /// next save does not destroy what the person had.
    pub fn load(&self) -> Settings {
        let Ok(raw) = std::fs::read_to_string(&self.path) else {
            return Settings::default();
        };
        serde_json::from_str(&raw).unwrap_or_else(|e| {
            let aside = self.path.with_extension("json.bad");
            eprintln!(
                "settings: {} is not valid ({e}); moved to {}",
                self.path.display(),
                aside.display()
            );
            let _ = std::fs::rename(&self.path, &aside);
            Settings::default()
        })
    }

    pub fn save(&self, settings: &Settings) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        write_atomic(
            &self.path,
            serde_json::to_string_pretty(settings)?.as_bytes(),
        )
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
