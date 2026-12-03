//! Finding something on a screenshot by name, from the map recorded when it was taken.
//!
//! An anchor is a field's technical name (`validity_date`), optionally with a kind
//! (`label:validity_date`, `field:`, `button:`, `column:`, `tab:`, `text:`, or `row:`
//! for a field together with its label), or the visible text (`Expiration`).

use anyhow::{bail, Result};

use crate::browser::Element;

/// A box on the screenshot, in its own pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    fn of(e: &Element) -> Area {
        Area {
            x: e.x,
            y: e.y,
            w: e.w,
            h: e.h,
        }
    }

    fn union(self, o: Area) -> Area {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Area {
            x,
            y,
            w: (self.x + self.w).max(o.x + o.w) - x,
            h: (self.y + self.h).max(o.y + o.h) - y,
        }
    }
}

/// Kinds tried, in order, for a bare name: what an annotation usually means.
const NAME_ORDER: [&str; 9] = [
    "field",
    "column",
    "button",
    "label",
    "tab",
    "statusbar",
    "status",
    "cell",
    "dialog",
];

/// Where `anchor` is on the screenshot described by `elements`.
pub fn locate(elements: &[Element], anchor: &str) -> Result<Area> {
    let anchor = anchor.trim();
    let (kind, wanted) = match anchor.split_once(':') {
        Some((k, rest)) if is_kind(k) => (Some(k), rest.trim()),
        _ => (None, anchor),
    };
    let by_name = |kind: &str| {
        elements
            .iter()
            .find(|e| e.kind == kind && !e.name.is_empty() && e.name == wanted)
    };
    let found = match kind {
        Some("row") => {
            let parts: Vec<Area> = ["label", "field"]
                .iter()
                .filter_map(|k| by_name(k))
                .map(Area::of)
                .collect();
            parts.into_iter().reduce(Area::union)
        }
        Some("text") => by_text(elements, wanted, None),
        Some(kind) => by_name(kind)
            .map(Area::of)
            .or_else(|| by_text(elements, wanted, Some(kind))),
        None => NAME_ORDER
            .iter()
            .find_map(|k| by_name(k))
            .map(Area::of)
            .or_else(|| by_text(elements, wanted, None)),
    };
    // Close enough: most of its words (by their stem) on one element of that kind,
    // as UI tests "heal" a label that changed a little.
    let found = found.or_else(|| close_match(elements, wanted, kind));
    match found {
        Some(area) => Ok(area),
        None => bail!(
            "Nothing called \"{anchor}\" on this screenshot. Available: {}.",
            available(elements)
        ),
    }
}

fn is_kind(k: &str) -> bool {
    matches!(
        k,
        "field"
            | "label"
            | "button"
            | "column"
            | "tab"
            | "text"
            | "row"
            | "statusbar"
            | "status"
            | "activity"
            | "message"
            | "dialog"
            | "cell"
    )
}

/// Visible text, exact (ignoring case) first, then contained.
/// The element showing `wanted`: an exact text before one that only contains it, and a
/// real element (button, field, label…) before loose text such as a chatter line; among
/// equals, the top-most one.
fn by_text(elements: &[Element], wanted: &str, kind: Option<&str>) -> Option<Area> {
    let lower = wanted.to_lowercase();
    if lower.is_empty() {
        return None;
    }
    let rank = |e: &Element| match e.kind.as_str() {
        "dialog" => 0,
        "button" | "status" => 1,
        "field" | "label" | "cell" => 2,
        "column" | "tab" | "statusbar" => 3,
        "activity" | "message" => 4,
        _ => 5,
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
            .map(Area::of)
    })
}

/// Word stems: lower case, letters and digits, first 5 characters.
fn stems(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '%')
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().take(5).collect())
        .collect()
}

/// The element whose words cover at least two thirds of `wanted`'s (and at least
/// two of them), best covered first.
fn close_match(elements: &[Element], wanted: &str, kind: Option<&str>) -> Option<Area> {
    let want = stems(wanted);
    if want.len() < 2 {
        return None;
    }
    elements
        .iter()
        .filter(|e| kind.is_none_or(|k| e.kind == k))
        .filter_map(|e| {
            let have = stems(&format!("{} {}", e.text, e.name.replace('_', " ")));
            let shared = want.iter().filter(|w| have.contains(w)).count();
            (shared >= 2 && shared * 3 >= want.len() * 2).then_some((shared, e))
        })
        .max_by_key(|(shared, _)| *shared)
        .map(|(_, e)| Area::of(e))
}

/// A short list of what can be pointed at, to help the assistant pick a valid anchor.
pub fn available(elements: &[Element]) -> String {
    let mut names: Vec<String> = elements
        .iter()
        .filter(|e| e.kind != "text")
        .map(|e| {
            if e.name.is_empty() {
                format!("{}:\"{}\"", e.kind, e.text)
            } else {
                format!("{}:{}", e.kind, e.name)
            }
        })
        .collect();
    if names.is_empty() {
        names = elements.iter().map(|e| format!("\"{}\"", e.text)).collect();
    }
    let mut seen = std::collections::HashSet::new();
    names.retain(|n| seen.insert(n.clone()));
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
            kind: kind.into(),
            name: name.into(),
            text: text.into(),
            x,
            y,
            w,
            h,
        }
    }

    #[test]
    fn a_close_enough_label_is_found_when_the_exact_one_is_not() {
        let els = vec![
            el(
                "activity",
                "",
                "Tomorrow: \u{201c}Discount approval: 20%\u{201d} for Mitchell Admin",
                900.0,
                200.0,
                300.0,
                40.0,
            ),
            el("tab", "", "Other Information", 100.0, 500.0, 120.0, 30.0),
            el(
                "button",
                "action_confirm",
                "Confirm",
                40.0,
                120.0,
                90.0,
                30.0,
            ),
        ];
        assert_eq!(
            locate(&els, "activity:Approve discount 20%").unwrap().x,
            900.0
        );
        assert_eq!(locate(&els, "tab:Other Info").unwrap().x, 100.0);
        // Half the words is not enough: another button must not be outlined instead.
        assert!(locate(&els, "button:Confirm Order").is_err());
    }

    #[test]
    fn the_list_of_what_is_there_names_each_thing_once() {
        let els: Vec<Element> = (0..6)
            .map(|i| {
                el(
                    "cell",
                    "price_unit",
                    "10",
                    0.0,
                    f64::from(i) * 20.0,
                    10.0,
                    10.0,
                )
            })
            .collect();
        let e = locate(&els, "column:discount").unwrap_err().to_string();
        assert_eq!(e.matches("cell:price_unit").count(), 1, "{e}");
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
        assert_eq!(locate(&els, "Approve").unwrap().x, 100.0);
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
        assert_eq!(locate(&els, "statusbar").unwrap().w, 300.0);
        assert_eq!(locate(&els, "status:assigned").unwrap().x, 900.0);
        assert_eq!(locate(&els, "status:Ready").unwrap().x, 900.0);
        assert_eq!(locate(&els, "activity:Grant Approval").unwrap().y, 400.0);
        // A pop-up is in front: its Save is the one the reader sees.
        assert_eq!(locate(&els, "Save").unwrap().x, 500.0);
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
        let a = locate(&form(), "validity_date").unwrap();
        assert_eq!((a.x, a.y, a.w, a.h), (590.0, 236.0, 295.0, 24.0));
    }

    #[test]
    fn a_kind_picks_the_label_button_or_column() {
        assert_eq!(locate(&form(), "label:validity_date").unwrap().x, 470.0);
        assert_eq!(locate(&form(), "button:action_confirm").unwrap().x, 147.0);
        assert_eq!(locate(&form(), "column:product_id").unwrap().y, 400.0);
    }

    #[test]
    fn a_row_is_the_label_and_its_field_together() {
        let a = locate(&form(), "row:validity_date").unwrap();
        assert_eq!((a.x, a.y), (470.0, 236.0));
        assert_eq!((a.w, a.h), (885.0 - 470.0, 24.0));
    }

    #[test]
    fn visible_text_works_too() {
        assert_eq!(locate(&form(), "Expiration").unwrap().x, 470.0);
        assert_eq!(locate(&form(), "send").unwrap().x, 16.0, "ignores case");
        assert_eq!(locate(&form(), "button:Send").unwrap().x, 16.0);
        assert_eq!(locate(&form(), "text:Confirm").unwrap().x, 147.0);
    }

    #[test]
    fn an_unknown_anchor_lists_what_is_there() {
        let err = locate(&form(), "partner_id").unwrap_err().to_string();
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
        assert_eq!(locate(&report, "Quotation #").unwrap().y, 500.0);
        let err = locate(&report, "nope").unwrap_err().to_string();
        assert!(err.contains("\"Quotation # S00003\""), "{err}");
    }
}
