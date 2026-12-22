//! The models each provider offers, shown in the chat's model picker.
//! Kept small and curated: the few models a business user should choose between,
//! with the default first.

use serde::{Deserialize, Serialize};

use crate::providers::Provider;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct Model {
    /// Value passed to the CLI's `--model` flag.
    pub id: String,
    /// Short human label, e.g. "Sonnet 5.5".
    pub label: String,
    /// Provider name, used to group the picker.
    pub provider: String,
    /// The effort the model's id fixes (e.g. `gemini-3.8-flash-low`): no other
    /// effort can be chosen with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<Effort>,
    /// The provider is not logged in, so the model cannot be chosen yet.
    pub locked: bool,
    /// The installed CLI is too old for this model: it is shown, but cannot be chosen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub needs_update: bool,
}

/// Reasoning effort levels, lowest first: Claude Code takes them as `--effort`;
/// an Antigravity model fixes its own in its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    const ALL: [Effort; 5] = [
        Effort::Low,
        Effort::Medium,
        Effort::High,
        Effort::Xhigh,
        Effort::Max,
    ];

    /// The value of the CLIs' `--effort` flag.
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
        }
    }

    /// The level a request asked for; an unknown one (e.g. remembered by an older
    /// app version) is left out rather than refused.
    pub fn parse_lenient(text: &str) -> Option<Effort> {
        Self::ALL.into_iter().find(|e| e.as_str() == text)
    }
}

fn model(provider: &str, (id, label, effort): (&str, &str, Option<Effort>)) -> Model {
    Model {
        id: id.into(),
        label: label.into(),
        provider: provider.into(),
        effort,
        locked: false,
        needs_update: false,
    }
}

/// Models for a provider, default first. Antigravity ids are those of `agy models`.
pub fn models(provider: Provider) -> Vec<Model> {
    let name = provider.display_name();
    let list: &[(&str, &str, Option<Effort>)] = match provider {
        Provider::Claude => &[
            // Used when the CLI cannot list its own (see `claude::catalog`): its
            // aliases, named after the models they stand for today.
            ("sonnet", "Sonnet 5.5", None),
            ("opus", "Opus 5.5", None),
            ("fable", "Fable 5.2", None),
            ("haiku", "Haiku 5.5", None),
        ],
        Provider::Antigravity => &[
            (
                "gemini-3.8-flash-medium",
                "Gemini 3.8 Flash (Medium)",
                Some(Effort::Medium),
            ),
            (
                "gemini-3.8-flash-high",
                "Gemini 3.8 Flash (High)",
                Some(Effort::High),
            ),
            (
                "gemini-3.8-flash-low",
                "Gemini 3.8 Flash (Low)",
                Some(Effort::Low),
            ),
            ("claude-sonnet-4-6", "Claude Sonnet 4.6 (Thinking)", None),
            (
                "claude-opus-4-6-thinking",
                "Claude Opus 4.6 (Thinking)",
                None,
            ),
            (
                "gpt-oss-120b-medium",
                "GPT-OSS 120B (Medium)",
                Some(Effort::Medium),
            ),
        ],
    };
    list.iter().map(|entry| model(name, *entry)).collect()
}

/// The models of every provider for one picker. Providers that are not `available`
/// (CLI missing or not logged in) are listed too, but locked. `claude` is what the
/// installed Claude Code lists, when it could be asked.
pub fn all_models(available: impl Fn(Provider) -> bool, claude: Option<Vec<Model>>) -> Vec<Model> {
    Provider::ALL
        .into_iter()
        .flat_map(|provider| {
            let locked = !available(provider);
            let list = match (provider, &claude) {
                (Provider::Claude, Some(listed)) => listed.clone(),
                _ => models(provider),
            };
            list.into_iter().map(move |m| Model { locked, ..m })
        })
        .collect()
}

/// Which provider answers a message: the chosen model's. Without one, a
/// started session keeps its provider and a new one takes `fallback`. Switching
/// provider mid-session is allowed: the new AI gets a handover of the session.
pub fn session_provider(
    own: Provider,
    started: bool,
    chosen: Option<Provider>,
    fallback: Provider,
) -> Provider {
    match chosen {
        Some(provider) => provider,
        None if started => own,
        None => fallback,
    }
}

/// Which provider offers this model id, if any.
pub fn provider_of(id: &str) -> Option<Provider> {
    // Antigravity's own list first: some of its ids also look like Claude Code ones.
    [Provider::Antigravity, Provider::Claude]
        .into_iter()
        .find(|p| is_valid(*p, id))
}

pub fn default_model(provider: Provider) -> String {
    if provider == Provider::Claude {
        // The app's choice, whatever order the CLI lists its models in.
        return "sonnet".into();
    }
    models(provider)
        .into_iter()
        .next()
        .expect("each provider has models")
        .id
}

/// The effort a model's id fixes, if any.
pub fn built_in_effort(id: &str) -> Option<Effort> {
    Provider::ALL
        .into_iter()
        .flat_map(models)
        .find(|m| m.id == id)
        .and_then(|m| m.effort)
}

/// Whether `id` is one of the provider's models. Guards against a stale choice
/// after the user switched provider.
pub fn is_valid(provider: Provider, id: &str) -> bool {
    match provider {
        // The CLI lists more than the app knows (and newer ones after an update):
        // any of its aliases or full model ids goes through.
        Provider::Claude => {
            CLAUDE_ALIASES.contains(&id)
                || (id.starts_with("claude-")
                    && !is_valid(Provider::Antigravity, id)
                    && id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-.[]".contains(c)))
        }
        Provider::Antigravity => models(provider).iter().any(|m| m.id == id),
    }
}

const CLAUDE_ALIASES: [&str; 7] = [
    "default", "sonnet", "opus", "haiku", "fable", "opusplan", "best",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_provider_lists_models_default_first() {
        let claude = models(Provider::Claude);
        assert_eq!(claude.first().unwrap().id, "sonnet");
        assert_eq!(default_model(Provider::Claude), "sonnet");
        assert_eq!(
            default_model(Provider::Antigravity),
            "gemini-3.8-flash-medium"
        );
    }

    #[test]
    fn the_models_claude_code_lists_replace_the_apps_own() {
        let listed = vec![model("Claude", ("claude-opus-5-6", "Opus 5.6", None))];
        let all = all_models(|_| true, Some(listed));
        let claude: Vec<&str> = all
            .iter()
            .filter(|m| m.provider == "Claude")
            .map(|m| m.label.as_str())
            .collect();
        assert_eq!(claude, ["Opus 5.6"]);
        assert!(is_valid(Provider::Claude, "claude-opus-5-6"));
        assert_eq!(default_model(Provider::Claude), "sonnet");
    }

    #[test]
    fn all_models_lists_every_provider_and_locks_the_unavailable_ones() {
        let all = all_models(|p| p == Provider::Claude, None);
        let first = all.first().unwrap();
        assert_eq!((first.id.as_str(), first.locked), ("sonnet", false));
        let agy: Vec<_> = all.iter().filter(|m| m.provider == "Antigravity").collect();
        assert_eq!(agy.len(), 6);
        assert!(agy.iter().all(|m| m.locked));
        let mut ids: Vec<_> = all.iter().map(|m| m.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(
            ids.len(),
            all.len(),
            "model ids must be unique across providers"
        );
    }

    #[test]
    fn only_known_effort_levels_are_kept() {
        assert_eq!(Effort::parse_lenient("high"), Some(Effort::High));
        assert_eq!(Effort::parse_lenient("turbo"), None);
    }

    #[test]
    fn the_chosen_model_decides_the_provider_even_mid_session() {
        use Provider::{Antigravity, Claude};
        assert_eq!(
            session_provider(Claude, false, Some(Antigravity), Claude),
            Antigravity
        );
        assert_eq!(
            session_provider(Claude, true, Some(Antigravity), Claude),
            Antigravity
        );
        assert_eq!(
            session_provider(Antigravity, true, None, Claude),
            Antigravity
        );
        assert_eq!(session_provider(Antigravity, false, None, Claude), Claude);
    }

    #[test]
    fn a_model_id_identifies_its_provider() {
        assert_eq!(provider_of("opus"), Some(Provider::Claude));
        assert_eq!(
            provider_of("gemini-3.8-flash-high"),
            Some(Provider::Antigravity)
        );
        assert_eq!(provider_of("nonsense"), None);
        assert_eq!(provider_of("claude-opus-5-6"), Some(Provider::Claude));
        assert_eq!(provider_of("claude-x; rm -rf"), None);
        assert_eq!(
            provider_of("claude-sonnet-4-6"),
            Some(Provider::Antigravity)
        );
    }

    #[test]
    fn models_carry_their_provider_and_start_unlocked() {
        let m = &models(Provider::Claude)[0];
        assert_eq!(m.provider, "Claude");
        assert!(!m.locked);
        let json = serde_json::to_value(m).unwrap();
        assert_eq!(json["provider"], "Claude");
        assert_eq!(json["locked"], false);
    }

    #[test]
    fn validity_is_scoped_to_the_provider() {
        assert!(is_valid(Provider::Claude, "opus"));
        assert!(!is_valid(Provider::Claude, "nonsense"));
    }
}
