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
    /// Short human label, e.g. "Sonnet (balanced)".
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
    }
}

/// Models for a provider, default first. Antigravity ids are those of `agy models`.
pub fn models(provider: Provider) -> Vec<Model> {
    let name = provider.display_name();
    let list: &[(&str, &str, Option<Effort>)] = match provider {
        Provider::Claude => &[
            ("sonnet", "Sonnet (balanced)", None),
            ("opus", "Opus (most capable)", None),
            ("haiku", "Haiku (fastest)", None),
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
/// (CLI missing or not logged in) are listed too, but locked.
pub fn all_models(available: impl Fn(Provider) -> bool) -> Vec<Model> {
    Provider::ALL
        .into_iter()
        .flat_map(|provider| {
            let locked = !available(provider);
            models(provider)
                .into_iter()
                .map(move |m| Model { locked, ..m })
        })
        .collect()
}

/// Which provider answers a message. A session belongs to the provider of its first
/// message (one AI per conversation: another one could not resume it), so once it
/// has started, a model of another provider is refused. Before that, the chosen
/// model decides, else `fallback`.
pub fn session_provider(
    own: Provider,
    started: bool,
    chosen: Option<Provider>,
    fallback: Provider,
) -> Result<Provider, String> {
    if !started {
        return Ok(chosen.unwrap_or(fallback));
    }
    match chosen {
        Some(other) if other != own => Err(format!(
            "This session uses {}. Start a new session to use {}.",
            own.display_name(),
            other.display_name()
        )),
        _ => Ok(own),
    }
}

/// Which provider offers this model id, if any.
pub fn provider_of(id: &str) -> Option<Provider> {
    Provider::ALL.into_iter().find(|p| is_valid(*p, id))
}

pub fn default_model(provider: Provider) -> String {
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
    models(provider).iter().any(|m| m.id == id)
}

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
    fn all_models_lists_every_provider_and_locks_the_unavailable_ones() {
        let all = all_models(|p| p == Provider::Claude);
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
    fn a_new_session_takes_the_provider_of_the_chosen_model() {
        let p = session_provider(
            Provider::Claude,
            false,
            Some(Provider::Antigravity),
            Provider::Claude,
        );
        assert_eq!(p, Ok(Provider::Antigravity));
        assert_eq!(
            session_provider(Provider::Claude, false, None, Provider::Claude),
            Ok(Provider::Claude)
        );
    }

    #[test]
    fn a_started_session_stays_with_its_provider() {
        assert_eq!(
            session_provider(Provider::Antigravity, true, None, Provider::Claude),
            Ok(Provider::Antigravity)
        );
        assert_eq!(
            session_provider(
                Provider::Antigravity,
                true,
                Some(Provider::Antigravity),
                Provider::Claude
            ),
            Ok(Provider::Antigravity)
        );
        let err = session_provider(
            Provider::Claude,
            true,
            Some(Provider::Antigravity),
            Provider::Claude,
        )
        .unwrap_err();
        assert!(err.contains("This session uses Claude"), "{err}");
    }

    #[test]
    fn a_model_id_identifies_its_provider() {
        assert_eq!(provider_of("opus"), Some(Provider::Claude));
        assert_eq!(
            provider_of("gemini-3.8-flash-high"),
            Some(Provider::Antigravity)
        );
        assert_eq!(provider_of("nonsense"), None);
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
