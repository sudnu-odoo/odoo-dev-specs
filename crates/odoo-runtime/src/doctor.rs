//! First-run environment check: reports whether everything the app needs is in
//! place (the system's programs as [`crate::system`] judges them, the Odoo source,
//! an AI CLI), with a short hint for whatever is missing. Pure logic: all system
//! access is injected, so the whole report is testable without the real machine.

use std::path::PathBuf;

use serde::Serialize;

use crate::system::{Requirement, SystemReport};

/// How a single requirement turned out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub enum Status {
    /// Present and usable.
    Ok,
    /// Usable, but something is off (e.g. only one AI CLI, no enterprise source).
    Warning,
    /// Missing; the app cannot do the related work until it is fixed.
    Missing,
}

/// One checked requirement, ready to show in Settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct Check {
    /// Stable identifier, e.g. "git" or "postgresql".
    pub key: String,
    /// Short human label, e.g. "PostgreSQL".
    pub label: String,
    pub status: Status,
    /// What was found (a version, a path, "not found"…).
    pub detail: String,
    /// What to do about it, shown only when not `Ok`.
    pub hint: Option<String>,
    /// Whether the app is unusable without this (missing → blocks first run).
    pub required: bool,
}

/// The whole environment report.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    /// True when every required check passed (nothing required is missing).
    pub fn is_ready(&self) -> bool {
        self.checks
            .iter()
            .all(|c| !c.required || c.status != Status::Missing)
    }
}

/// What the app needs beyond the system's programs, gathered by the caller.
#[derive(Debug, Clone, Default)]
pub struct Probe {
    /// Odoo source folders already downloaded (`.../sources/<version>/odoo`).
    pub odoo_sources: Vec<PathBuf>,
    /// The AI assistants installed, by name (e.g. "Claude Code").
    pub assistants: Vec<String>,
}

/// Build the report: the system's requirements as [`crate::system::report`]
/// judges them, then the Odoo source and the AI assistants.
pub fn check(system: &SystemReport, probe: &Probe) -> Report {
    let mut checks: Vec<Check> = system.requirements.iter().map(requirement).collect();
    checks.push(check_source(probe));
    checks.push(check_ai(probe));
    Report { checks }
}

fn requirement(r: &Requirement) -> Check {
    if r.ok {
        ok(r.key, r.label, "ready".into(), true)
    } else {
        let hint = format!("{} {}", r.problem, r.help);
        problem(
            r.key,
            r.label,
            Status::Missing,
            r.problem.clone(),
            &hint,
            true,
        )
    }
}

fn ok(key: &str, label: &str, detail: String, required: bool) -> Check {
    Check {
        key: key.into(),
        label: label.into(),
        status: Status::Ok,
        detail,
        hint: None,
        required,
    }
}

fn problem(
    key: &str,
    label: &str,
    status: Status,
    detail: String,
    hint: &str,
    required: bool,
) -> Check {
    Check {
        key: key.into(),
        label: label.into(),
        status,
        detail,
        hint: Some(hint.into()),
        required,
    }
}

fn check_source(p: &Probe) -> Check {
    // `.../sources/<version>/odoo`: the version is the parent folder's name.
    let versions: Vec<String> = p
        .odoo_sources
        .iter()
        .filter_map(|s| Some(s.parent()?.file_name()?.to_string_lossy().into_owned()))
        .collect();
    if versions.is_empty() {
        problem(
            "odoo_source",
            "Odoo source",
            Status::Warning,
            "not downloaded yet".into(),
            "Downloaded automatically the first time a screenshot of a version is taken (a few hundred MB).",
            false,
        )
    } else {
        ok("odoo_source", "Odoo source", versions.join(", "), false)
    }
}

fn check_ai(p: &Probe) -> Check {
    if p.assistants.is_empty() {
        problem(
            "ai",
            "AI assistant",
            Status::Missing,
            "none installed".into(),
            "Install Claude Code (`claude`) or Antigravity (`agy`) and sign in. The assistant writes the specs.",
            true,
        )
    } else {
        ok("ai", "AI assistant", p.assistants.join(", "), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{report, SystemProbe};

    fn machine() -> SystemProbe {
        SystemProbe {
            postgres_installed: true,
            postgres_running: true,
            postgres_user: true,
            python: Some((3, 12)),
            python_venv: true,
            git: true,
            chrome: true,
            pdf_tools: true,
            postgres_cluster: true,
            postgres_port_taken: false,
            postgres_login_error: None,
        }
    }

    fn full() -> Probe {
        Probe {
            odoo_sources: vec![
                "/rt/sources/18.0/odoo".into(),
                "/rt/sources/19.0/odoo".into(),
            ],
            assistants: vec!["Claude Code".into(), "Antigravity".into()],
        }
    }

    fn get<'a>(report: &'a Report, key: &str) -> &'a Check {
        report
            .checks
            .iter()
            .find(|c| c.key == key)
            .unwrap_or_else(|| panic!("no check {key}"))
    }

    #[test]
    fn a_full_setup_is_ready() {
        let report = check(&report(&machine()), &full());
        assert!(report.is_ready());
        let keys: Vec<&str> = report.checks.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "postgresql",
                "python",
                "git",
                "pdf",
                "chrome",
                "odoo_source",
                "ai"
            ]
        );
        assert!(report.checks.iter().all(|c| c.status == Status::Ok));
        for c in &report.checks {
            assert_eq!(c.hint.is_some(), c.status != Status::Ok, "{}", c.key);
        }
    }

    #[test]
    fn the_system_checks_say_what_the_setup_screen_says() {
        let stopped = SystemProbe {
            postgres_running: false,
            postgres_user: false,
            ..machine()
        };
        let system = report(&stopped);
        let report = check(&system, &full());
        let pg = get(&report, "postgresql");
        assert_eq!(pg.status, Status::Missing);
        assert!(pg.required);
        assert_eq!(pg.detail, system.requirements[0].problem);
        assert!(pg.hint.as_ref().unwrap().contains("PostgreSQL"));
        assert!(!report.is_ready());
    }

    #[test]
    fn downloaded_versions_are_listed() {
        assert_eq!(
            get(&check(&report(&machine()), &full()), "odoo_source").detail,
            "18.0, 19.0"
        );
    }

    #[test]
    fn no_source_yet_is_only_a_warning() {
        let report = check(
            &report(&machine()),
            &Probe {
                odoo_sources: vec![],
                ..full()
            },
        );
        let src = get(&report, "odoo_source");
        assert_eq!(src.status, Status::Warning);
        assert!(src.hint.as_ref().unwrap().contains("automatically"));
        // Downloaded on first use: never blocks the first run.
        assert!(report.is_ready());
    }

    #[test]
    fn missing_ai_cli_blocks_and_either_assistant_is_enough() {
        let none = check(
            &report(&machine()),
            &Probe {
                assistants: vec![],
                ..full()
            },
        );
        assert_eq!(get(&none, "ai").status, Status::Missing);
        assert!(!none.is_ready());
        let only_agy = check(
            &report(&machine()),
            &Probe {
                assistants: vec!["Antigravity".into()],
                ..full()
            },
        );
        assert_eq!(get(&only_agy, "ai").detail, "Antigravity");
        assert!(only_agy.is_ready());
    }
}
