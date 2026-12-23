//! How much of each AI service's plan is used, for the status bar.
//!
//! Claude Code keeps its sign-in in `.credentials.json`; with it, Anthropic's
//! usage endpoint reports the 5-hour and weekly windows Claude Code's `/usage`
//! shows. The request itself is made by the app (this crate does no network);
//! this module reads the sign-in, parses the answer and keeps the last good one,
//! since the endpoint is rate limited.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::providers::Provider;

/// Anthropic's endpoint behind Claude Code's `/usage`.
pub const CLAUDE_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
/// The beta the endpoint asks OAuth callers to name.
pub const CLAUDE_OAUTH_BETA: &str = "oauth-2025-04-20";

/// One limit window: how much is used, and when it starts again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsageWindow {
    /// 0–100.
    pub used_percent: f64,
    /// When the window resets: an RFC 3339 date, or Unix seconds as digits.
    pub resets_at: Option<String>,
}

/// What the status bar shows for one AI service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderUsage {
    pub provider: Provider,
    /// The plan, e.g. "Team"; None when unknown.
    pub plan: Option<String>,
    pub session: Option<UsageWindow>,
    pub weekly: Option<UsageWindow>,
    /// False when the service does not report usage (Antigravity) or is not signed in.
    pub available: bool,
    /// Why the last refresh failed; the windows are then the last good ones.
    pub error: Option<String>,
    /// When the windows were fetched, in Unix milliseconds; None before any success.
    pub updated_at: Option<u64>,
}

impl ProviderUsage {
    fn unavailable(provider: Provider, why: Option<String>) -> Self {
        Self {
            provider,
            plan: None,
            session: None,
            weekly: None,
            available: false,
            error: why,
            updated_at: None,
        }
    }
}

/// Claude Code's sign-in, as far as usage needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct ClaudeSignIn {
    pub access_token: String,
    pub plan: Option<String>,
}

/// Where Claude Code keeps its sign-in: `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
pub fn claude_credentials_path() -> Option<PathBuf> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".claude")))?;
    Some(dir.join(".credentials.json"))
}

/// Read the sign-in; None when Claude Code is not signed in with a subscription.
pub fn read_claude_sign_in(path: &Path) -> Option<ClaudeSignIn> {
    let text = std::fs::read_to_string(path).ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    let oauth = json.get("claudeAiOauth")?;
    let token = oauth.get("accessToken")?.as_str()?.trim();
    if token.is_empty() {
        return None;
    }
    let plan = oauth
        .get("subscriptionType")
        .and_then(Value::as_str)
        .map(plan_label);
    Some(ClaudeSignIn {
        access_token: token.to_string(),
        plan,
    })
}

/// "team" → "Team", "max" → "Max".
fn plan_label(raw: &str) -> String {
    let mut chars = raw.trim().chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn window(value: Option<&Value>) -> Option<UsageWindow> {
    let w = value?;
    let used = w
        .get("utilization")
        .or_else(|| w.get("used_percentage"))
        .and_then(Value::as_f64)?;
    let resets_at = match w.get("resets_at") {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(Value::Number(n)) => n.as_i64().map(|s| s.to_string()),
        _ => None,
    };
    Some(UsageWindow {
        used_percent: used.clamp(0.0, 100.0),
        resets_at,
    })
}

/// The 5-hour and weekly windows from the endpoint's answer.
///
/// # Errors
/// The answer is not JSON.
pub fn parse_claude_usage(
    body: &str,
) -> anyhow::Result<(Option<UsageWindow>, Option<UsageWindow>)> {
    let json: Value = serde_json::from_str(body)?;
    Ok((window(json.get("five_hour")), window(json.get("seven_day"))))
}

/// The message for a refused request, as Orca words it.
pub fn claude_error(status: u16) -> String {
    match status {
        401 | 403 => "Claude Code's sign-in has expired. Open Claude Code to sign in again.".into(),
        429 => "Claude usage is rate limited right now.".into(),
        s => format!("Anthropic answered {s}."),
    }
}

/// The last answer per service, so a failed or too-soon refresh shows it again.
pub struct UsageCache {
    claude: Mutex<Option<(Instant, ProviderUsage)>>,
}

/// Refreshes closer together than this reuse the last answer, unless forced.
pub const MIN_REFRESH: Duration = Duration::from_secs(60);

impl Default for UsageCache {
    fn default() -> Self {
        Self {
            claude: Mutex::new(None),
        }
    }
}

impl UsageCache {
    /// The cached Claude answer when it is recent enough to skip a request.
    pub fn fresh_claude(&self, force: bool) -> Option<ProviderUsage> {
        let held = self.claude.lock().ok()?;
        let (at, usage) = held.as_ref()?;
        (!force && at.elapsed() < MIN_REFRESH && usage.error.is_none()).then(|| usage.clone())
    }

    /// Record a request's outcome; a failure keeps the last good windows, with the error.
    pub fn record_claude(
        &self,
        plan: Option<String>,
        outcome: Result<(Option<UsageWindow>, Option<UsageWindow>), String>,
        now_ms: u64,
    ) -> ProviderUsage {
        let Ok(mut held) = self.claude.lock() else {
            return ProviderUsage::unavailable(
                Provider::Claude,
                Some("Usage is unavailable.".into()),
            );
        };
        let usage = match outcome {
            Ok((session, weekly)) => ProviderUsage {
                provider: Provider::Claude,
                plan,
                session,
                weekly,
                available: true,
                error: None,
                updated_at: Some(now_ms),
            },
            Err(error) => match held.as_ref() {
                Some((_, last)) if last.updated_at.is_some() => ProviderUsage {
                    error: Some(error),
                    plan: plan.or_else(|| last.plan.clone()),
                    ..last.clone()
                },
                _ => ProviderUsage {
                    plan,
                    available: true,
                    error: Some(error),
                    ..ProviderUsage::unavailable(Provider::Claude, None)
                },
            },
        };
        *held = Some((Instant::now(), usage.clone()));
        usage
    }
}

/// Claude when it is not signed in with a subscription (an API key has no plan windows).
pub fn claude_not_signed_in() -> ProviderUsage {
    ProviderUsage::unavailable(Provider::Claude, None)
}

/// Antigravity's CLI does not report its quota.
pub fn antigravity() -> ProviderUsage {
    ProviderUsage::unavailable(Provider::Antigravity, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_windows_and_keeps_percent_in_range() {
        let (session, weekly) = parse_claude_usage(
            r#"{"five_hour":{"utilization":12.5,"resets_at":"2026-12-23T15:00:00+00:00"},
                "seven_day":{"utilization":144,"resets_at":1767000000},
                "seven_day_opus":null}"#,
        )
        .unwrap();
        assert_eq!(
            session,
            Some(UsageWindow {
                used_percent: 12.5,
                resets_at: Some("2026-12-23T15:00:00+00:00".into())
            })
        );
        let weekly = weekly.unwrap();
        assert_eq!(weekly.used_percent, 100.0);
        assert_eq!(weekly.resets_at.as_deref(), Some("1767000000"));
    }

    #[test]
    fn a_missing_or_empty_window_is_none() {
        let (session, weekly) = parse_claude_usage(r#"{"five_hour":null}"#).unwrap();
        assert!(session.is_none() && weekly.is_none());
        assert!(parse_claude_usage("<html>").is_err());
    }

    #[test]
    fn reads_the_sign_in_and_its_plan() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".credentials.json");
        std::fs::write(
            &path,
            r#"{"claudeAiOauth":{"accessToken":"tok","subscriptionType":"team"}}"#,
        )
        .unwrap();
        assert_eq!(
            read_claude_sign_in(&path),
            Some(ClaudeSignIn {
                access_token: "tok".into(),
                plan: Some("Team".into())
            })
        );
        std::fs::write(&path, r#"{"mcpOAuth":{}}"#).unwrap();
        assert_eq!(read_claude_sign_in(&path), None);
        assert_eq!(read_claude_sign_in(&dir.path().join("none.json")), None);
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_windows_with_the_error() {
        let cache = UsageCache::default();
        let w = UsageWindow {
            used_percent: 44.0,
            resets_at: None,
        };
        let ok = cache.record_claude(Some("Team".into()), Ok((None, Some(w.clone()))), 1);
        assert!(ok.error.is_none());
        assert_eq!(cache.fresh_claude(false), Some(ok));
        assert_eq!(cache.fresh_claude(true), None);

        let failed = cache.record_claude(None, Err(claude_error(429)), 2);
        assert_eq!(failed.weekly, Some(w));
        assert_eq!(failed.updated_at, Some(1));
        assert_eq!(failed.plan.as_deref(), Some("Team"));
        assert_eq!(
            failed.error.as_deref(),
            Some("Claude usage is rate limited right now.")
        );
        // A failure is retried at the next refresh, not held for a minute.
        assert_eq!(cache.fresh_claude(false), None);
    }

    #[test]
    fn a_first_failure_has_no_windows() {
        let cache = UsageCache::default();
        let failed = cache.record_claude(None, Err(claude_error(401)), 5);
        assert!(failed.session.is_none() && failed.updated_at.is_none());
        assert!(failed.error.unwrap().contains("sign in again"));
    }
}
