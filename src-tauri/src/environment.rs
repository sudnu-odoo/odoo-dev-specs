//! The AI assistants on this machine, and opening a terminal for their login.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use odoo_runtime::process::run_with_timeout;
use specs_core::locate::locate;
use specs_core::providers::Provider;
use specs_core::providers::{self, ProviderStatus};

/// Is each AI provider installed and logged in? Asks the CLIs themselves.
pub fn provider_status() -> Vec<ProviderStatus> {
    let claude = locate("claude");
    let claude_in = claude.as_ref().is_some_and(|p| {
        output_within(p, &["auth", "status", "--json"], LOGIN_CHECK)
            .is_some_and(|out| providers::claude_logged_in(&out))
    });
    let agy = locate("agy");
    // agy has no status command; listing models needs a login and fails without one.
    let agy_in = agy
        .as_ref()
        .is_some_and(|p| output_within(p, &["models"], LOGIN_CHECK).is_some());

    vec![
        status(Provider::Claude, claude, claude_in),
        status(Provider::Antigravity, agy, agy_in),
    ]
}

/// How long a CLI may take to say whether it is logged in.
const LOGIN_CHECK: Duration = Duration::from_secs(10);

fn status(provider: Provider, program: Option<PathBuf>, logged_in: bool) -> ProviderStatus {
    ProviderStatus {
        provider,
        name: provider.display_name().into(),
        installed: program.is_some(),
        logged_in,
        program,
    }
}

/// Stdout of a successful run that finished in time; `None` otherwise.
fn output_within(program: &Path, args: &[&str], limit: Duration) -> Option<String> {
    let out = run_with_timeout(Command::new(program).args(args), limit).ok()??;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Run `command` in a new terminal window, so the user can follow a login.
pub fn open_in_terminal(command: &[String]) -> Result<(), String> {
    let terminal = providers::TERMINALS.iter().find_map(|t| locate(t)).ok_or(
        "No terminal app found. Run the login command yourself: ".to_string() + &command.join(" "),
    )?;
    Command::new(&terminal)
        .args(providers::terminal_args(&terminal, command))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open {}: {e}", terminal.display()))
}
