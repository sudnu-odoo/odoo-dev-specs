//! The state of each client module on a database, and the checks made before
//! installing one so that a module that cannot work never blocks the others.

use std::fs;
use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;

use super::record::InstallRecord;
use crate::project_context::ProjectModule;

/// Where a client module stands on one database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum ModuleState {
    /// Installed and matching the project's copy.
    UpToDate,
    /// Installed, but its files changed since; updated before the next AI turn.
    UpdateReady,
    /// In the project but not installed on this database.
    NotInstalled,
    CantInstall {
        reason: CantInstallReason,
    },
    /// Still installed here but no longer in the project.
    RemovedFromFolder,
}

/// Why a client module cannot be installed on a database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum CantInstallReason {
    /// It depends on a module neither Odoo nor the client provides here.
    MissingDependency { module: String },
    /// Its manifest is written for another Odoo version.
    OtherVersion { version: String },
    /// Odoo refused it; `log` is what Odoo said.
    OdooError { log: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModuleStatus {
    pub name: String,
    pub state: ModuleState,
}

/// What a database has to offer a client module: the modules it could depend on
/// and the Odoo version it runs.
pub(super) struct Target<'a> {
    pub version: &'a str,
    /// Odoo's own modules for this database plus the client's.
    pub available: &'a [String],
}

/// Why `module` cannot be installed on `target`, found before asking Odoo.
pub(super) fn blocker(module: &ProjectModule, target: &Target) -> Option<CantInstallReason> {
    let manifest = fs::read_to_string(module.dir.join("__manifest__.py")).unwrap_or_default();
    if let Some(version) = odoo_version(&manifest).filter(|v| v != target.version) {
        return Some(CantInstallReason::OtherVersion { version });
    }
    depends(&manifest)
        .into_iter()
        .find(|d| !target.available.contains(d))
        .map(|module| CantInstallReason::MissingDependency { module })
}

/// The state of each wanted module, followed by those still installed that the
/// project no longer has.
pub(super) fn states(
    wanted: &[ProjectModule],
    installed: &[String],
    record: &InstallRecord,
    target: &Target,
) -> Vec<ModuleStatus> {
    let mut statuses: Vec<ModuleStatus> = wanted
        .iter()
        .map(|m| ModuleStatus {
            name: m.name.clone(),
            state: state(m, installed, record, target),
        })
        .collect();
    statuses.extend(
        record
            .installed
            .keys()
            .filter(|name| installed.contains(name))
            .filter(|name| !wanted.iter().any(|m| &m.name == *name))
            .map(|name| ModuleStatus {
                name: name.clone(),
                state: ModuleState::RemovedFromFolder,
            }),
    );
    statuses
}

fn state(
    module: &ProjectModule,
    installed: &[String],
    record: &InstallRecord,
    target: &Target,
) -> ModuleState {
    if installed.contains(&module.name) {
        // Installed before the app kept records: taken as it is now.
        return match record.installed.get(&module.name) {
            Some(stamp) if *stamp != module.stamp => ModuleState::UpdateReady,
            _ => ModuleState::UpToDate,
        };
    }
    if let Some(reason) = blocker(module, target) {
        return ModuleState::CantInstall { reason };
    }
    match record.failed.get(&module.name) {
        Some(log) => ModuleState::CantInstall {
            reason: CantInstallReason::OdooError { log: log.clone() },
        },
        None => ModuleState::NotInstalled,
    }
}

/// The Odoo series a manifest's version is written for: "17.0" from
/// "17.0.1.2.0" or "saas~17.4.1.0.0". A plain module version ("1.0") names none.
pub(super) fn odoo_version(manifest: &str) -> Option<String> {
    static VERSION: OnceLock<Regex> = OnceLock::new();
    let re = VERSION.get_or_init(|| {
        Regex::new(r#"['"]version['"]\s*:\s*['"](?:saas~)?(\d{1,2}\.\d)\.\d+\.\d+\.\d+['"]"#)
            .expect("valid regex")
    });
    re.captures(manifest).map(|c| c[1].to_string())
}

fn depends(manifest: &str) -> Vec<String> {
    static DEPENDS: OnceLock<Regex> = OnceLock::new();
    static NAME: OnceLock<Regex> = OnceLock::new();
    let list = DEPENDS
        .get_or_init(|| Regex::new(r#"['"]depends['"]\s*:\s*\[([^\]]*)\]"#).expect("valid regex"));
    let name = NAME.get_or_init(|| Regex::new(r#"['"]([\w.]+)['"]"#).expect("valid regex"));
    list.captures(manifest)
        .map(|c| {
            name.captures_iter(&c[1])
                .map(|n| n[1].to_string())
                .collect()
        })
        .unwrap_or_default()
}
