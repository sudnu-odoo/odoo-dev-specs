//! One question to Claude Code outside any session, answered as plain text.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{ensure, Context, Result};

/// Ask `prompt` and return the answer. No tools, no MCP servers: it only writes text.
///
/// # Errors
/// The CLI cannot be run, fails, or takes longer than three minutes.
pub fn ask(program: &Path, prompt: &str) -> Result<String> {
    let output = odoo_runtime::process::run_with_input(
        Command::new(program).args([
            "-p",
            "--output-format",
            "text",
            "--strict-mcp-config",
            "--tools",
            "",
        ]),
        Some(prompt.as_bytes()),
        Duration::from_secs(180),
    )
    .context("running Claude Code")?
    .context("Claude Code took too long to answer")?;
    ensure!(
        output.status.success(),
        "Claude Code could not answer: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
