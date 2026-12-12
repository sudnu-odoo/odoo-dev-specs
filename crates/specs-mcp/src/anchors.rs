//! Finding something on a screenshot by name, from the map recorded when it was taken.
//!
//! An anchor is a field's technical name (`validity_date`), optionally with a kind
//! (`label:validity_date`, `field:`, `button:`, `column:`, `tab:`, `text:`, or `row:`
//! for a field together with its label), or the visible text (`Expiration`).

use std::fmt;

use anyhow::{bail, Result};
use excalidraw::Rect;

use crate::browser::{Element, Kind};

/// What a note, link or tool points at on a screenshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    /// A bare name or visible text: the kinds of [`NAME_ORDER`] are tried, then texts.
    Any(String),
    /// `kind:name`, e.g. `button:action_confirm`, or `kind:text` for an element
    /// without a name.
    Of(Kind, String),
    /// `row:name`: a field together with its label.
    Row(String),
}

impl From<&str> for Anchor {
    fn from(text: &str) -> Anchor {
        let text = text.trim();
        match text.split_once(':') {
            Some(("row", name)) => Anchor::Row(name.trim().to_string()),
            Some((kind, name)) => match Kind::named(kind) {
                Some(kind) => Anchor::Of(kind, name.trim().to_string()),
                None => Anchor::Any(text.to_string()),
            },
            None => Anchor::Any(text.to_string()),
        }
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Anchor::Any(name) => f.write_str(name),
            Anchor::Of(kind, name) => write!(f, "{kind}:{name}"),
            Anchor::Row(name) => write!(f, "row:{name}"),
        }
    }
}

/// Kinds tried, in order, for a bare name: what an annotation usually means.
const NAME_ORDER: [Kind; 9] = [
    Kind::Field,
    Kind::Column,
    Kind::Button,
    Kind::Label,
    Kind::Tab,
    Kind::Statusbar,
    Kind::Status,
    Kind::Cell,
    Kind::Dialog,
];

/// Where `anchor` is on the screenshot described by `elements`.
pub fn locate(elements: &[Element], anchor: &Anchor) -> Result<Rect> {
    let by_name = |kind: Kind, wanted: &str| {
        elements
            .iter()
            .find(|e| e.kind == kind && !e.name.is_empty() && e.name == wanted)
    };
    let found = match anchor {
        Anchor::Row(wanted) => [Kind::Label, Kind::Field]
            .into_iter()
            .filter_map(|k| by_name(k, wanted))
            .map(Element::rect)
            .reduce(|a, b| a.union(&b)),
        Anchor::Of(Kind::Text, wanted) => by_text(elements, wanted, None),
        Anchor::Of(kind, wanted) => by_name(*kind, wanted)
            .map(Element::rect)
            .or_else(|| by_text(elements, wanted, Some(*kind))),
        Anchor::Any(wanted) => NAME_ORDER
            .into_iter()
            .find_map(|k| by_name(k, wanted))
            .map(Element::rect)
            .or_else(|| by_text(elements, wanted, None)),
    };
    // An activity is made by the screen's own scenario, so its exact words vary;
    // when it is the only one on the screen, it is the one meant.
    let found = found.or_else(|| {
        let mut activities = elements.iter().filter(|e| e.kind == Kind::Activity);
        match (anchor, activities.next(), activities.next()) {
            (Anchor::Of(Kind::Activity, _), Some(only), None) => Some(only.rect()),
            _ => None,
        }
    });
    match found {
        Some(area) => Ok(area),
        None => bail!(
            "Nothing called \"{anchor}\" on this screenshot. Available: {}.",
            available(elements)
        ),
    }
}

/// The element showing `wanted`: an exact text before one that only contains it, and a
/// real element (button, field, label…) before loose text such as a chatter line; among
/// equals, the top-most one.
fn by_text(elements: &[Element], wanted: &str, kind: Option<Kind>) -> Option<Rect> {
    let lower = wanted.to_lowercase();
    if lower.is_empty() {
        return None;
    }
    let rank = |e: &Element| match e.kind {
        Kind::Dialog => 0,
        Kind::Button | Kind::Status => 1,
        Kind::Field | Kind::Label | Kind::Cell => 2,
        Kind::Column | Kind::Tab | Kind::Statusbar => 3,
        Kind::Activity | Kind::Message => 4,
        Kind::Text | Kind::Unknown => 5,
    };
    [true, false].iter().find_map(|&exact| {
        elements
            .iter()
            .filter(|e| kind.is_none_or(|k| e.kind == k))
            .filter(|e| {
                let t = e.text.to_lowercase();
                if exact {
                    t == lower
                } else {
                    t.contains(&lower)
                }
            })
            .min_by(|a, b| {
                rank(a)
                    .cmp(&rank(b))
                    .then(a.y.total_cmp(&b.y))
                    .then(a.x.total_cmp(&b.x))
            })
            .map(Element::rect)
    })
}

/// A short list of what can be pointed at, to help the assistant pick a valid anchor.
fn available(elements: &[Element]) -> String {
    let mut names: Vec<String> = elements
        .iter()
        .filter(|e| !matches!(e.kind, Kind::Text | Kind::Unknown))
        .map(|e| e.anchor().to_string())
        .collect();
    if names.is_empty() {
        names = elements.iter().map(|e| format!("\"{}\"", e.text)).collect();
    }
    names.dedup();
    let shown: Vec<String> = names.iter().take(40).cloned().collect();
    let more = names.len().saturating_sub(shown.len());
    if more > 0 {
        format!("{} and {more} more", shown.join(", "))
    } else if shown.is_empty() {
        "nothing (no map for this screenshot)".into()
    } else {
        shown.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(kind: &str, name: &str, text: &str, x: f64, y: f64, w: f64, h: f64) -> Element {
        Element {
            kind: Kind::named(kind).unwrap(),
            name: name.into(),
            text: text.into(),
            x,
            y,
            w,
            h,
        }
    }

    #[test]
    fn the_only_activity_on_a_screen_is_the_one_meant_whatever_its_exact_words() {
        let one = vec![el(
            "activity",
            "",
            "Tomorrow: Discount approval: 20% for Mitchell Admin",
            900.0,
            300.0,
            300.0,
            40.0,
        )];
        assert_eq!(
            locate(&one, &"activity:Discount approval: 20% on S00002".into())
                .unwrap()
                .x,
            900.0
        );
        // Two activities: which one is meant is unknown, so it is not guessed.
        let mut two = one;
        two.push(el(
            "activity",
            "",
            "Call the vendor",
            900.0,
            360.0,
            300.0,
            40.0,
        ));
        assert!(locate(&two, &"activity:Discount approval: 20% on S00002".into()).is_err());
    }

    #[test]
    fn a_button_wins_over_the_same_words_in_the_chatter() {
        let els = vec![
            el("message", "", "Approve", 900.0, 400.0, 60.0, 16.0),
            el(
                "button",
                "action_approve",
                "Approve",
                100.0,
                120.0,
                80.0,
                30.0,
            ),
        ];
        assert_eq!(locate(&els, &"Approve".into()).unwrap().x, 100.0);
    }

    #[test]
    fn statuses_activities_and_pop_ups_have_their_own_kinds() {
        let els = vec![
            el(
                "statusbar",
                "statusbar",
                "Draft Ready Done",
                800.0,
                100.0,
                300.0,
                30.0,
            ),
            el("status", "assigned", "Ready", 900.0, 100.0, 80.0, 30.0),
            el(
                "activity",
                "",
                "Grant Approval for Manager 1",
                900.0,
                400.0,
                200.0,
                40.0,
            ),
            el("dialog", "", "Save", 500.0, 600.0, 60.0, 30.0),
            el("button", "", "Save", 100.0, 120.0, 60.0, 30.0),
        ];
        assert_eq!(locate(&els, &"statusbar".into()).unwrap().w, 300.0);
        assert_eq!(locate(&els, &"status:assigned".into()).unwrap().x, 900.0);
        assert_eq!(locate(&els, &"status:Ready".into()).unwrap().x, 900.0);
        assert_eq!(
            locate(&els, &"activity:Grant Approval".into()).unwrap().y,
            400.0
        );
        // A pop-up is in front: its Save is the one the reader sees.
        assert_eq!(locate(&els, &"Save".into()).unwrap().x, 500.0);
    }

    fn form() -> Vec<Element> {
        vec![
            el(
                "label",
                "validity_date",
                "Expiration",
                470.0,
                240.0,
                80.0,
                20.0,
            ),
            el(
                "field",
                "validity_date",
                "Dec 17",
                590.0,
                236.0,
                295.0,
                24.0,
            ),
            el(
                "button",
                "action_confirm",
                "Confirm",
                147.0,
                116.0,
                82.0,
                36.0,
            ),
            el("button", "", "Send", 16.0, 116.0, 62.0, 36.0),
            el("column", "product_id", "Product", 20.0, 400.0, 300.0, 30.0),
        ]
    }

    #[test]
    fn a_bare_name_means_the_field() {
        let a = locate(&form(), &"validity_date".into()).unwrap();
        assert_eq!((a.x, a.y, a.w, a.h), (590.0, 236.0, 295.0, 24.0));
    }

    #[test]
    fn a_kind_picks_the_label_button_or_column() {
        assert_eq!(
            locate(&form(), &"label:validity_date".into()).unwrap().x,
            470.0
        );
        assert_eq!(
            locate(&form(), &"button:action_confirm".into()).unwrap().x,
            147.0
        );
        assert_eq!(
            locate(&form(), &"column:product_id".into()).unwrap().y,
            400.0
        );
    }

    #[test]
    fn a_row_is_the_label_and_its_field_together() {
        let a = locate(&form(), &"row:validity_date".into()).unwrap();
        assert_eq!((a.x, a.y), (470.0, 236.0));
        assert_eq!((a.w, a.h), (885.0 - 470.0, 24.0));
    }

    #[test]
    fn visible_text_works_too() {
        assert_eq!(locate(&form(), &"Expiration".into()).unwrap().x, 470.0);
        assert_eq!(
            locate(&form(), &"send".into()).unwrap().x,
            16.0,
            "ignores case"
        );
        assert_eq!(locate(&form(), &"button:Send".into()).unwrap().x, 16.0);
        assert_eq!(locate(&form(), &"text:Confirm".into()).unwrap().x, 147.0);
    }

    #[test]
    fn an_unknown_anchor_lists_what_is_there() {
        let err = locate(&form(), &"partner_id".into())
            .unwrap_err()
            .to_string();
        assert!(err.contains("partner_id"), "{err}");
        assert!(err.contains("field:validity_date"), "{err}");
        assert!(err.contains("button:\"Send\""), "{err}");
    }

    #[test]
    fn a_report_is_pointed_at_by_its_texts() {
        let report = vec![el(
            "text",
            "",
            "Quotation # S00003",
            60.0,
            500.0,
            220.0,
            24.0,
        )];
        assert_eq!(locate(&report, &"Quotation #".into()).unwrap().y, 500.0);
        let err = locate(&report, &"nope".into()).unwrap_err().to_string();
        assert!(err.contains("\"Quotation # S00003\""), "{err}");
    }
}
