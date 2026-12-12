//! What is done to a plan before its screenshots: fixes, the prototype it implies,
//! and what each screenshot must show.

use crate::anchors::Anchor;
use crate::browser::Kind;

use super::schema::{FieldPlace, NoteSide, Screen, SpecPlan};

/// The fields a screen's notes point at and its new fields: the screenshot opens the
/// tab that holds them.
pub fn wanted_fields(screen: &Screen) -> Vec<String> {
    let mut want: Vec<String> = Vec::new();
    let anchored = screen
        .notes
        .iter()
        .filter_map(|n| n.anchor.as_deref())
        .filter_map(|a| match Anchor::from(a) {
            Anchor::Of(Kind::Field | Kind::Label, name) | Anchor::Row(name) | Anchor::Any(name) => {
                Some(name)
            }
            Anchor::Of(..) => None,
        });
    let new_fields = screen.new_fields.iter().map(|f| f.technical.clone());
    for name in anchored.chain(new_fields) {
        if crate::proto::is_field_name(&name) && !want.contains(&name) {
            want.push(name.to_string());
        }
    }
    want
}

/// Fixes made here rather than sent back for a rebuild: the prototype completed,
/// what the layout cannot do dropped (a note side other than left or right, a new
/// field's unknown place), and comparisons with a number said in words in the prose
/// ("Total > 5,000" becomes "Total above 5,000").
pub fn heal(plan: &mut SpecPlan) {
    if let Some(proto) = plan.prototype.as_mut() {
        complete_prototype(proto);
    }
    for screen in plan.sections.iter_mut().flat_map(|s| &mut s.screens) {
        for note in &mut screen.notes {
            if note.side == Some(NoteSide::Other) {
                note.side = None;
            }
        }
        for f in &mut screen.new_fields {
            if f.place == Some(FieldPlace::Other) {
                f.place = None;
            }
        }
    }
    for text in prose_mut(plan) {
        *text = operators_in_words(text);
    }
}

/// What Odoo adds by itself, so asking for it fails: a new model's name field
/// (x_name); and what Studio adds with the first amount: its currency.
pub(super) fn complete_prototype(proto: &mut crate::proto::Prototype) {
    let new: Vec<String> = proto.models.iter().map(|m| m.model.clone()).collect();
    proto
        .fields
        .retain(|f| !(f.name == "x_name" && new.contains(&f.model)));
    for model in &new {
        let has = |n: &str| {
            proto
                .fields
                .iter()
                .any(|f| &f.model == model && f.name == n)
        };
        let amounts = proto
            .fields
            .iter()
            .any(|f| &f.model == model && f.field_type == "monetary");
        if amounts && !has("x_currency_id") && !has("x_currency") {
            proto.fields.push(crate::proto::ProtoField {
                model: model.clone(),
                name: "x_currency_id".into(),
                label: "Currency".into(),
                field_type: "many2one".into(),
                relation: Some("res.currency".into()),
                selection: vec![],
                after: None,
                list_after: None,
                tab: None,
            });
        }
    }
}

/// The plan's sentences for the reader. Names, anchors, pages, labels, example values
/// and scenario contents are matched against Odoo and stay as written.
pub(super) fn prose_mut(plan: &mut SpecPlan) -> Vec<&mut String> {
    let mut out: Vec<&mut String> = vec![&mut plan.title, &mut plan.need];
    out.extend(&mut plan.context);
    out.extend(&mut plan.tests);
    out.extend(plan.links.iter_mut().filter_map(|l| l.label.as_mut()));
    for section in &mut plan.sections {
        out.push(&mut section.title);
        out.extend(&mut section.text);
        out.extend(section.note.as_mut());
        for screen in &mut section.screens {
            out.extend(screen.condition.as_mut());
            out.extend(screen.caption.as_mut());
            for note in &mut screen.notes {
                out.extend(&mut note.lines);
            }
            for f in &mut screen.new_fields {
                out.extend(
                    [
                        &mut f.required,
                        &mut f.default,
                        &mut f.invisible,
                        &mut f.readonly,
                        &mut f.domain,
                        &mut f.compute,
                        &mut f.extra,
                    ]
                    .into_iter()
                    .filter_map(Option::as_mut),
                );
            }
            for b in &mut screen.new_buttons {
                out.extend(b.invisible.as_mut());
                out.extend(b.action.as_mut());
                out.extend(&mut b.lines);
            }
        }
    }
    out
}

/// " > 5,000" becomes " above 5,000" (and >=, <=, < alike); a comparison of two
/// names stays, for the wording check to flag.
pub(super) fn operators_in_words(text: &str) -> String {
    let mut out = text.to_string();
    for (op, word) in [
        (">=", "at least"),
        ("<=", "at most"),
        (">", "above"),
        ("<", "below"),
    ] {
        let pattern = format!(" {op} ");
        let mut from = 0;
        while let Some(at) = out[from..].find(&pattern).map(|i| i + from) {
            let rest = &out[at + pattern.len()..];
            let number = rest
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || "$€£¥".contains(c));
            if number {
                out.replace_range(at..at + pattern.len(), &format!(" {word} "));
                from = at + word.len() + 2;
            } else {
                from = at + pattern.len();
            }
        }
    }
    out
}

/// Every screen of the plan, in order.
/// New fields the plan lists on a screen but did not prototype are prototyped all the
/// same, so they are really on the screenshot (never text written over it). Only for
/// a screen whose model is known, and types that can be made as data.
pub fn auto_prototype(plan: &mut SpecPlan) {
    let mut added = Vec::new();
    for screen in plan.sections.iter().flat_map(|s| &s.screens) {
        let Some(model) = screen.model.as_deref().filter(|m| !m.is_empty()) else {
            continue;
        };
        for f in &screen.new_fields {
            // "float on stock.move": a field of the screen's lines, not of the screen.
            let (field_type, owner) = match f.field_type.split_once(" on ") {
                Some((t, m)) if !m.trim().is_empty() => (t, Some(m.trim())),
                _ => (f.field_type.as_str(), None),
            };
            let mut words = field_type.split([' ', '(', ')']).filter(|w| !w.is_empty());
            let kind = words.next().unwrap_or_default().to_lowercase();
            let relation = words
                .next()
                .filter(|_| kind.starts_with("many2"))
                .map(String::from);
            if !crate::proto::can_make(&kind) || (kind.starts_with("many2") && relation.is_none()) {
                continue;
            }
            let lines = owner.is_some_and(|m| m != model);
            added.push(crate::proto::ProtoField {
                model: owner.unwrap_or(model).to_string(),
                name: proto_name(&f.technical),
                label: f.label.clone(),
                selection: if kind == "selection" {
                    vec![f.value.clone().unwrap_or_else(|| "Value".into())]
                } else {
                    vec![]
                },
                field_type: kind,
                relation,
                after: (!lines && f.tab.is_none() && !f.near.is_empty()).then(|| f.near.clone()),
                list_after: (lines && !f.near.is_empty()).then(|| f.near.clone()),
                tab: f.tab.clone(),
            });
        }
    }
    let buttons: Vec<crate::proto::ProtoButton> = plan
        .sections
        .iter()
        .flat_map(|s| &s.screens)
        .filter_map(|screen| Some((screen.model.clone().filter(|m| !m.is_empty())?, screen)))
        .flat_map(|(model, screen)| {
            screen
                .new_buttons
                .iter()
                .map(move |b| crate::proto::ProtoButton {
                    model: model.clone(),
                    label: b.label.clone(),
                    after: b.after.clone(),
                    smart: b.smart,
                    value: b.value.clone(),
                })
        })
        .collect();
    // A column a note points at may be hidden by default (optional): show it, so
    // the note lands on it without the AI having to know.
    let shows: Vec<crate::proto::ProtoShow> = plan
        .sections
        .iter()
        .flat_map(|s| &s.screens)
        .filter(|screen| !screen.page.starts_with("model:"))
        .filter_map(|screen| Some((screen.model.clone().filter(|m| !m.is_empty())?, screen)))
        .flat_map(|(model, screen)| {
            screen.notes.iter().filter_map(move |n| {
                let Anchor::Of(Kind::Column | Kind::Cell, field) =
                    Anchor::from(n.anchor.as_deref()?)
                else {
                    return None;
                };
                crate::proto::is_field_name(&field).then(|| crate::proto::ProtoShow {
                    model: model.clone(),
                    field,
                })
            })
        })
        .collect();
    let proto = plan.prototype.get_or_insert_with(Default::default);
    for c in shows {
        if !proto
            .shows
            .iter()
            .any(|p| p.model == c.model && p.field == c.field)
        {
            proto.shows.push(c);
        }
    }
    for b in buttons {
        if !proto
            .buttons
            .iter()
            .any(|p| p.label == b.label && p.model == b.model)
        {
            proto.buttons.push(b);
        }
    }
    for f in added {
        // Declared already, on this model or another (a pop-up's or the lines'
        // own field shown on this screen): it belongs there.
        if !proto.fields.iter().any(|p| p.name == f.name) {
            proto.fields.push(f);
        }
    }
}

/// The prototype's name for a new field: Studio-like data fields start with x_.
pub(super) fn proto_name(technical: &str) -> String {
    let clean: String = technical
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.starts_with("x_") {
        clean
    } else {
        format!("x_{clean}")
    }
}

/// Whether a screen's screenshot must show the chatter (activities, messages): only
/// when a note or a link points into it. Elsewhere it is hidden, so the form takes
/// the whole width and notes sit next to what they point at instead of their
/// arrows crossing the chatter.
pub fn needs_chatter(plan: &SpecPlan, screen: &Screen) -> bool {
    let into = |a: &str| {
        let a = a.trim().to_lowercase();
        a.starts_with("activity:") || a.starts_with("message:") || a.contains("chatter")
    };
    screen
        .notes
        .iter()
        .filter_map(|n| n.anchor.as_deref())
        .any(into)
        || plan.links.iter().any(|l| {
            (l.from == screen.name && l.from_anchor.as_deref().is_some_and(into))
                || (l.to == screen.name && l.to_anchor.as_deref().is_some_and(into))
        })
}
