//! The plain-text report of the setup to paste to whoever helps, with the
//! person's home folder and user name hidden.

use std::path::{Path, PathBuf};

use crate::runtime::{BrokenSource, VersionInfo};
use crate::system::SystemReport;

/// An AI assistant as the report lists it.
#[derive(Debug, Clone)]
pub struct AssistantLine {
    pub name: String,
    pub installed: bool,
    pub logged_in: bool,
}

/// Everything the report lists.
#[derive(Debug, Clone)]
pub struct SupportReport<'a> {
    pub app_version: &'a str,
    pub system: &'a SystemReport,
    pub versions: &'a [VersionInfo],
    pub broken: &'a [BrokenSource],
    pub assistants: &'a [AssistantLine],
    /// Setup steps that failed in this run of the app: (step, message).
    pub failed_steps: &'a [(String, String)],
    pub home: &'a Path,
    pub user: &'a str,
}

impl SupportReport<'_> {
    pub fn render(&self) -> String {
        let mut lines = vec![
            format!("Odoo Dev Specs {}", self.app_version),
            String::new(),
            "Tools".into(),
        ];
        for r in &self.system.requirements {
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
        for v in self.versions {
            lines.push(format!(
                "  {}  community {}  enterprise {}  python {}",
                v.version,
                shown(&v.community_path),
                shown(&v.enterprise_path),
                if v.python_ready { "ready" } else { "not ready" }
            ));
        }
        for b in self.broken {
            lines.push(format!(
                "  MISSING {} {:?}: {}",
                b.version,
                b.edition,
                b.path.display()
            ));
        }
        lines.push("AI assistants".into());
        for a in self.assistants {
            let state = match (a.installed, a.logged_in) {
                (false, _) => "not installed",
                (true, false) => "not logged in",
                (true, true) => "ready",
            };
            lines.push(format!("  {}: {state}", a.name));
        }
        if !self.failed_steps.is_empty() {
            lines.push("Failed steps".into());
            lines.extend(
                self.failed_steps
                    .iter()
                    .map(|(step, message)| format!("  {step}: {message}")),
            );
        }
        redact(&lines.join("\n"), self.home, self.user)
    }
}

/// Hide the home folder (shown as ~) and the user name.
fn redact(text: &str, home: &Path, user: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_and_a_long_enough_user_name_are_hidden() {
        let text = "/home/maria/odoo and /srv/maria/x and \"maria\" and mariachi";
        assert_eq!(
            redact(text, Path::new("/home/maria"), "maria"),
            "~/odoo and /srv/<user>/x and \"<user>\" and mariachi"
        );
        // A two-letter name would also match inside ordinary words.
        assert_eq!(
            redact("/srv/al/x \"al\"", Path::new("/"), "al"),
            "/srv/al/x \"al\""
        );
    }
}
