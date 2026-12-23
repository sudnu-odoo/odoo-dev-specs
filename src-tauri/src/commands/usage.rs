use specs_core::usage::{self, ProviderUsage, UsageWindow};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::State;

use super::{AppState, CmdResult};

const TIMEOUT: Duration = Duration::from_secs(10);

/// How much of each AI service's plan is used. `force` skips the one-minute reuse
/// of the last answer (the refresh button).
#[tauri::command]
pub async fn ai_usage(state: State<'_, AppState>, force: bool) -> CmdResult<Vec<ProviderUsage>> {
    Ok(vec![claude(&state, force).await, usage::antigravity()])
}

async fn claude(state: &AppState, force: bool) -> ProviderUsage {
    if let Some(usage) = state.usage.fresh_claude(force) {
        return usage;
    }
    let sign_in = tauri::async_runtime::spawn_blocking(|| {
        usage::claude_credentials_path().and_then(|p| usage::read_claude_sign_in(&p))
    })
    .await
    .ok()
    .flatten();
    let Some(sign_in) = sign_in else {
        return usage::claude_not_signed_in();
    };
    let outcome = fetch_claude(&sign_in.access_token).await;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    state.usage.record_claude(sign_in.plan, outcome, now)
}

type Windows = (Option<UsageWindow>, Option<UsageWindow>);

async fn fetch_claude(token: &str) -> Result<Windows, String> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let answer = client
        .get(usage::CLAUDE_USAGE_URL)
        .bearer_auth(token)
        .header("anthropic-beta", usage::CLAUDE_OAUTH_BETA)
        .send()
        .await
        .map_err(|_| "Could not reach Anthropic to check usage.".to_string())?;
    let status = answer.status();
    if !status.is_success() {
        return Err(usage::claude_error(status.as_u16()));
    }
    let body = answer.text().await.map_err(|e| e.to_string())?;
    usage::parse_claude_usage(&body).map_err(|_| "Anthropic's answer could not be read.".into())
}
