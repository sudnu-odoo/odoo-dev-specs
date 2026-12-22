//! The models the installed Claude Code offers, read from the CLI itself (as Orca
//! does): `list_models` over stream-json answers without an API turn.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::models::Model;

const REQUEST: &str =
    "{\"type\":\"control_request\",\"request_id\":\"models\",\"request\":{\"subtype\":\"list_models\"}}\n";

/// The CLI's own picker list: its main models, newer ones it cannot run yet first
/// (as Orca shows them), then the others in its order. Older models it only shows
/// under "more" and its "Default" row are left out.
///
/// # Errors
/// The CLI cannot be run, takes too long, or is too old to answer.
pub fn list_models(program: &Path) -> Result<Vec<Model>> {
    let output = odoo_runtime::process::run_with_input(
        Command::new(program).args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--strict-mcp-config",
        ]),
        Some(REQUEST.as_bytes()),
        Duration::from_secs(20),
    )
    .context("running Claude Code")?
    .context("Claude Code took too long to list its models")?;
    parse(&String::from_utf8_lossy(&output.stdout))
        .context("this Claude Code does not list its models")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    value: String,
    display_name: String,
    #[serde(default)]
    overflow: bool,
    /// A newer model this CLI knows of but cannot run.
    #[serde(default)]
    disabled: bool,
}

/// The models in the CLI's answer to `list_models`; none when it did not answer.
pub fn parse(stdout: &str) -> Option<Vec<Model>> {
    let rows = stdout.lines().find_map(|line| {
        let v: serde_json::Value = serde_json::from_str(line).ok()?;
        let response = v.get("response")?;
        (response.get("subtype")?.as_str()? == "success").then_some(())?;
        serde_json::from_value::<Vec<Row>>(response.get("response")?.get("models")?.clone()).ok()
    })?;
    let mut models: Vec<Model> = rows
        .into_iter()
        .filter(|r| !r.overflow && r.value != "default")
        .map(|r| Model {
            label: r
                .display_name
                .strip_prefix("Claude ")
                .unwrap_or(&r.display_name)
                .to_string(),
            provider: crate::providers::Provider::Claude.display_name().into(),
            effort: None,
            locked: false,
            needs_update: r.disabled,
            id: r.value,
        })
        .collect();
    // Stable: the CLI's order is kept within each group.
    models.sort_by_key(|m| !m.needs_update);
    (!models.is_empty()).then_some(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_main_models_in_the_clis_order() {
        let out = r#"{"type":"system","subtype":"init"}
{"type":"control_response","response":{"subtype":"success","request_id":"models","response":{"models":[{"value":"default","displayName":"Default (recommended)"},{"value":"opus","displayName":"Opus 5.5"},{"value":"sonnet","displayName":"Sonnet 5.5"},{"value":"fable","displayName":"Fable 5.2"},{"value":"claude-opus-5","displayName":"Claude Opus 5","overflow":true},{"value":"claude-opus-5-6","displayName":"Opus 5.6","disabled":true}]}}}"#;
        let models = parse(out).unwrap();
        let named: Vec<(&str, &str)> = models
            .iter()
            .map(|m| (m.id.as_str(), m.label.as_str()))
            .collect();
        assert_eq!(
            named,
            [
                ("claude-opus-5-6", "Opus 5.6"),
                ("opus", "Opus 5.5"),
                ("sonnet", "Sonnet 5.5"),
                ("fable", "Fable 5.2")
            ]
        );
        assert!(models[0].needs_update && !models[1].needs_update);
    }

    #[test]
    fn an_old_cli_that_refuses_gives_nothing() {
        let out = r#"{"type":"control_response","response":{"subtype":"error","error":"unknown subtype"}}"#;
        assert!(parse(out).is_none());
    }
}
