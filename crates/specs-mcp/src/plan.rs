//! A whole spec described as content (sections, screens, notes, new fields, tests)
//! and laid out by code: the assistant decides what to say, never where it goes.
//! One plan replaces dozens of drawing calls, and nothing can overlap by accident.

use std::collections::HashMap;

use anyhow::{bail, ensure, Result};
use excalidraw::{Color, Placement, Scene, Target};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::anchors;
use crate::browser::{Element, ShotProblem};

/// Elements made by the builder carry this tag, so a new plan replaces them.
pub const TAG: &str = "spec_build";

const TITLE: f64 = 36.0;
const HEADING: f64 = 28.0;
const BODY: f64 = 20.0;
const SMALL: f64 = 16.0;
const LINE: f64 = BODY * 1.25;
const SCREEN_WIDTH: f64 = 1400.0;
const SIDE_SCREEN_WIDTH: f64 = 1000.0;
/// From a screenshot's right edge to its notes, and the notes' width.
const NOTES_GAP: f64 = 60.0;
const SECTION_GAP: f64 = 100.0;
const PANEL_PADDING: f64 = 30.0;
const BLOCK_GAP: f64 = 60.0;

#[derive(Debug, Clone, serde::Serialize, Deserialize, JsonSchema)]
pub struct SpecPlan {
    /// The feature in a few words, e.g. "Delivery deadline on quotations".
    pub title: String,
    /// One line: what the client needs.
    pub need: String,
    /// Business context, 3 to 5 short lines (why, hosting, any unusual flow).
    #[serde(default)]
    pub context: Vec<String>,
    /// Odoo version for the screenshots, e.g. "19.0".
    pub version: String,
    /// Modules the screens need, e.g. ["sale_management"].
    #[serde(default)]
    pub modules: Vec<String>,
    /// New fields and models created for real on the local database just for the
    /// screenshots (removed right after), so "to be" screens show them in place.
    pub prototype: Option<crate::proto::Prototype>,
    /// The parts of the spec, top to bottom.
    pub sections: Vec<Section>,
    /// Dashed red arrows between two screens (by screen name), carrying a rule.
    #[serde(default)]
    pub links: Vec<Link>,
    /// Test cases, e.g. "Salesperson: confirms a quotation without the date -> blocked".
    #[serde(default)]
    pub tests: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, Deserialize, JsonSchema)]
pub struct Section {
    /// One requirement or business flow, in one plain frame; numbered for you,
    /// e.g. "Revise a quotation".
    pub title: String,
    /// Up to 8 short lines under the heading, in business words; numbered steps are fine.
    #[serde(default)]
    pub text: Vec<String>,
    /// A condition for the whole section, shown in orange at its top, e.g. "NOTE: only
    /// for transfers whose operation type has an approver".
    #[serde(default)]
    pub note: Option<String>,
    /// Real Odoo screens of this requirement, top to bottom.
    #[serde(default)]
    pub screens: Vec<Screen>,
    /// Put the screens next to each other, when that reads better (e.g. before / after).
    #[serde(default, alias = "side_by_side")]
    pub horizontal: bool,
}

#[derive(Debug, Clone, serde::Serialize, Deserialize, JsonSchema)]
pub struct Screen {
    /// The case or condition this screen shows, in orange above it, e.g. "IF APPROVED",
    /// "CASE 2: created from a purchase order", "IF Unlock = TRUE".
    #[serde(default)]
    pub condition: Option<String>,
    /// Put a copy of the record in the state this screen shows before taking it (the
    /// original demo record is never changed): call its buttons, set values, schedule
    /// activities, open a pop-up. Needs `model` and a page ending with the record id.
    #[serde(default)]
    pub scenario: Option<crate::scenario::Scenario>,
    /// Short unique name, e.g. "quotation_form"; also the screenshot's file name.
    pub name: String,
    /// Path on the local Odoo, e.g. "/odoo/sales/3" or "/report/html/sale.report_saleorder/3";
    /// for a prototype's new model "model:x_name" (its list) or "model:x_name/new".
    pub page: String,
    /// Model shown, e.g. "sale.order"; written above the screenshot.
    pub model: Option<String>,
    /// Short caption above it, e.g. "CURRENT", "EXPECTED", "Step 2: validate the delivery".
    pub caption: Option<String>,
    /// Browser size in pixels (default 1440 x 900).
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Red notes on existing parts of the screen.
    #[serde(default)]
    pub notes: Vec<Note>,
    /// Fields, columns or buttons that do not exist yet, drawn where they will appear.
    #[serde(default)]
    pub new_fields: Vec<NewField>,
    /// Buttons that do not exist yet: created on the screen's form for the
    /// screenshot, then outlined with their note.
    #[serde(default)]
    pub new_buttons: Vec<NewButton>,
}

#[derive(Debug, Clone, serde::Serialize, Deserialize, JsonSchema)]
pub struct NewButton {
    /// Text on the button, e.g. "Ask Approval".
    pub label: String,
    /// Header button: the existing button it comes after, e.g. "action_confirm".
    /// Not needed on a new model's form.
    #[serde(default)]
    pub after: Option<String>,
    /// A smart button (top right) instead, with an example count `value`.
    #[serde(default)]
    pub smart: bool,
    #[serde(default)]
    pub value: Option<String>,
    /// The method it calls, e.g. "action_ask_approval".
    #[serde(default)]
    pub method: Option<String>,
    /// When it is hidden, in plain words, e.g. "except in Draft".
    #[serde(default)]
    pub invisible: Option<String>,
    /// What a click does, in plain words, e.g. "status becomes To Approve, the team leader gets an activity".
    #[serde(default)]
    pub action: Option<String>,
    /// More rule lines if needed.
    #[serde(default)]
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, Deserialize, JsonSchema)]
pub struct Note {
    /// "left" or "right" (default) of the screenshot: put a note on the side of what it
    /// points at, so arrows stay short.
    #[serde(default)]
    pub side: Option<NoteSide>,
    /// The note, one short idea per line.
    pub lines: Vec<String>,
    /// What it is about on the screenshot (e.g. "button:action_confirm", "row:validity_date",
    /// "Expiration"); the note gets an arrow to it. Leave out for a general note.
    pub anchor: Option<String>,
    /// Outline what the anchor names in red (default true).
    pub outline: Option<bool>,
}

/// The side of the screenshot a note goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum NoteSide {
    Left,
    Right,
    /// Any other word: dropped by [`heal`], refused by [`validate`].
    #[serde(other)]
    #[schemars(skip)]
    Other,
}

/// Where a new field goes next to its `near` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FieldPlace {
    Below,
    Right,
    /// Any other word: dropped by [`heal`], refused by [`validate`].
    #[serde(other)]
    #[schemars(skip)]
    Other,
}

#[derive(Debug, Clone, serde::Serialize, Deserialize, JsonSchema)]
pub struct NewField {
    /// Technical name of the existing field it goes next to, e.g. "validity_date".
    #[serde(default)]
    pub near: String,
    /// Or a new tab it goes in, by its label, e.g. "Approval" (made after the
    /// form's last tab, with the other new fields of that tab).
    #[serde(default)]
    pub tab: Option<String>,
    /// "below" (default) or "right" of that field.
    pub place: Option<FieldPlace>,
    /// Label as the user will see it, e.g. "Delivery Deadline".
    pub label: String,
    /// Example value shown as if filled in, e.g. "12/20/2026".
    pub value: Option<String>,
    /// Technical name, e.g. "x_delivery_deadline".
    pub technical: String,
    /// Field type, e.g. "date", "many2one (res.partner)".
    #[serde(rename = "type")]
    pub field_type: String,
    /// Its rules, each optional, in plain words for consultants and sales (never code
    /// expressions): required "once Submitted", default "today", invisible "while in
    /// Draft", readonly "once Approved", domain "only products that can be purchased",
    /// compute "unit price x quantity".
    #[serde(default)]
    pub required: Option<String>,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub invisible: Option<String>,
    #[serde(default)]
    pub readonly: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub compute: Option<String>,
    /// One more short line if really needed, e.g. "auto fill: from [project_id]".
    pub extra: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, Deserialize, JsonSchema)]
pub struct Link {
    /// Screen name the arrow starts from.
    pub from: String,
    /// Screen name it points to.
    pub to: String,
    /// The rule it carries, e.g. "partner_id = the user's partner".
    pub label: Option<String>,
    /// Start the arrow on this element of the `from` screen (e.g. the button that is
    /// clicked) instead of the screen's edge.
    #[serde(default)]
    pub from_anchor: Option<String>,
    /// End the arrow on this element of the `to` screen.
    #[serde(default)]
    pub to_anchor: Option<String>,
}

/// A screenshot ready to place: its file (inside the session), the PNG, its map and
/// what its scenario could not show.
pub struct ShotData {
    pub path: String,
    pub png: Vec<u8>,
    pub map: Vec<Element>,
    pub problems: Vec<ShotProblem>,
}

/// What was built, and what could not be done as asked.
#[derive(Debug, Default)]
pub struct Report {
    pub elements: usize,
    pub warnings: Vec<String>,
}

/// Plan mistakes found before any screenshot is taken.
pub fn validate(plan: &SpecPlan) -> Result<()> {
    ensure!(!plan.sections.is_empty(), "Give at least one section.");
    if let Some(p) = &plan.prototype {
        p.validate()?;
    }
    let new_models: Vec<&str> = plan
        .prototype
        .iter()
        .flat_map(|p| &p.models)
        .map(|m| m.model.as_str())
        .collect();
    let mut names = Vec::new();
    for screen in plan.sections.iter().flat_map(|s| &s.screens) {
        ensure!(
            !names.contains(&screen.name),
            "Two screens are called \"{}\": give each a unique name.",
            screen.name
        );
        names.push(screen.name.clone());
        if let Some(sc) = &screen.scenario {
            crate::scenario::validate(screen.model.as_deref(), &screen.page, sc)?;
        }
        if let Some(model) = screen.page.strip_prefix("model:") {
            let model = model.split('/').next().unwrap_or(model);
            ensure!(
                new_models.contains(&model),
                "Screen \"{}\" shows {model}, which is not a new model of the prototype.",
                screen.name
            );
        }
        for f in &screen.new_fields {
            ensure!(
                f.place != Some(FieldPlace::Other),
                "New field {} has an unknown place: use \"below\" or \"right\".",
                f.technical
            );
        }
    }
    for link in &plan.links {
        for end in [&link.from, &link.to] {
            ensure!(
                names.contains(end),
                "The link refers to \"{end}\", which is not a screen name."
            );
        }
    }
    for section in &plan.sections {
        ensure!(
            section.text.len() <= MAX_TEXT_LINES,
            "Section \"{}\" has {} lines of text: keep it to {MAX_TEXT_LINES}.",
            section.title,
            section.text.len()
        );
        for screen in &section.screens {
            for note in &screen.notes {
                ensure!(
                    note.side != Some(NoteSide::Other),
                    "A note on screen \"{}\" has an unknown side: use left or right.",
                    screen.name
                );
                ensure!(
                    note.lines.len() <= MAX_NOTE_LINES,
                    "A note on screen \"{}\" has {} lines: keep each note to {MAX_NOTE_LINES} lines (split it or shorten it).",
                    screen.name,
                    note.lines.len()
                );
            }
        }
    }
    Ok(())
}

/// A note lists the rules of one element (invisible, read-only, domain, auto fill,
/// formula…), so it may be longer than a line or two.
const MAX_NOTE_LINES: usize = 5;

/// Colours carry no meaning: each element (its outline, arrow and note) takes the
/// next one, so neighbours differ. Orange is kept for conditions and cases.
const PALETTE: [Color; 4] = [Color::Red, Color::Blue, Color::Green, Color::Purple];

const MAX_TEXT_LINES: usize = 2;

/// Business words, not code: the reader is a business analyst and a developer who
/// knows Odoo, so "cancel this quotation", not "action_cancel()".
fn plain(lines: &[String]) -> Result<()> {
    for line in lines {
        let code = line.contains("()")
            || line.contains("record.")
            || line.contains("self.")
            || line.contains("env[");
        ensure!(
            !code,
            "\"{line}\" reads like code: write it in business words (e.g. \"cancel this quotation\")."
        );
        let expression = ["==", "!=", ">=", "<=", " < ", "[(", "('", "&&", "||"]
            .iter()
            .any(|op| line.contains(op))
            || compares(line);
        let lower = line.to_lowercase();
        if let Some(words) = [
            "automation rule",
            "server action",
            "scheduled action",
            "odoo online",
            "odoo.sh",
            "base_automation",
            "ir.actions",
        ]
        .iter()
        .find(|w| lower.contains(*w))
        {
            anyhow::bail!(
                "\"{line}\" says how it is built ({words}): the drawing shows what the user sees and does. Say how it is built in the chat."
            );
        }
        let internal = line
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .find(|w| {
                [
                    "action_",
                    "button_",
                    "print_",
                    "group_",
                    "_compute",
                    "_onchange",
                ]
                .iter()
                .any(|p| w.starts_with(p))
                    || w.contains(".report_")
                    || w.contains(".action_")
                    || w.contains(".group_")
            });
        if let Some(name) = internal {
            anyhow::bail!(
                "\"{line}\" names \"{name}\": only models and fields keep technical names. Say the button, report or setting by its label."
            );
        }
        ensure!(
            !expression,
            "\"{line}\" is a code expression: say it in plain words for consultants and sales (e.g. \"cannot be changed once Approved\", \"only products that can be purchased\"); field names in brackets are fine."
        );
    }
    Ok(())
}

/// The fields a screen's notes point at and its new fields: the screenshot opens the
/// tab that holds them.
pub fn wanted_fields(screen: &Screen) -> Vec<String> {
    let mut want: Vec<String> = Vec::new();
    let anchored = screen
        .notes
        .iter()
        .filter_map(|n| n.anchor.as_deref())
        .filter_map(|a| match a.split_once(':') {
            Some(("field" | "row" | "label", name)) => Some(name.trim()),
            None => Some(a.trim()),
            _ => None,
        });
    for name in anchored.chain(screen.new_fields.iter().map(|f| f.technical.as_str())) {
        if crate::proto::is_field_name(name) && !want.iter().any(|w| w == name) {
            want.push(name.to_string());
        }
    }
    want
}

/// Whether " > " compares two things rather than walk a menu path such as
/// "Employees > Departments" (a capitalised word on both sides).
fn compares(line: &str) -> bool {
    let parts: Vec<&str> = line.split(" > ").collect();
    parts.windows(2).any(|w| {
        let before = w[0].split_whitespace().last().unwrap_or("");
        let after = w[1].split_whitespace().next().unwrap_or("");
        let menu = |word: &str| word.chars().next().is_some_and(char::is_uppercase);
        !(menu(before) && menu(after))
    })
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
fn complete_prototype(proto: &mut crate::proto::Prototype) {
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
fn prose_mut(plan: &mut SpecPlan) -> Vec<&mut String> {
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
fn operators_in_words(text: &str) -> String {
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
                let anchor = n.anchor.as_deref()?;
                let (kind, field) = anchor.split_once(':')?;
                let field = field.trim();
                (matches!(kind, "column" | "cell") && crate::proto::is_field_name(field)).then(
                    || crate::proto::ProtoShow {
                        model: model.clone(),
                        field: field.to_string(),
                    },
                )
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
fn proto_name(technical: &str) -> String {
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

pub fn screens(plan: &SpecPlan) -> Vec<&Screen> {
    plan.sections.iter().flat_map(|s| &s.screens).collect()
}

/// Replace what an earlier plan built with the layout of this one. Elements the user
/// or the assistant added by hand are kept (below the new spec when they were there).
/// Lay the spec out on the scene: title, context, sections, links. Returns the
/// builder (to finish and check) and the y under the last section.
fn draw<'a>(
    scene: &'a mut Scene,
    plan: &SpecPlan,
    shots: &HashMap<String, ShotData>,
    hints: Hints,
    top: f64,
) -> Result<(Builder<'a>, f64)> {
    let mut b = Builder {
        scene,
        made: Vec::new(),
        images: HashMap::new(),
        warnings: Vec::new(),
        painted: 0,
        missing: Vec::new(),
        placed_inside: Vec::new(),
        lanes: Vec::new(),
        ports: Vec::new(),
        rows: Vec::new(),
        hints,
        learnt: Hints::default(),
        new_models: plan
            .prototype
            .iter()
            .flat_map(|p| &p.models)
            .map(|m| {
                let name = m.technical.clone().unwrap_or_else(|| m.model.clone());
                (m.model.clone(), format!("[NEW] {} ({name})", m.label))
            })
            .collect(),
    };
    let mut y = top;
    y = b.text(&plan.title, 0.0, y, TITLE, None) + 12.0;
    y = b.text(&plan.need, 0.0, y, BODY, None) + 24.0;
    if !plan.context.is_empty() {
        y = b.text("Business context", 0.0, y, HEADING, None) + 12.0;
        y = b.text(&plan.context.join("\n"), 0.0, y, BODY, None);
    }
    for (n, section) in plan.sections.iter().enumerate() {
        let framed = plan.sections.len() > 1;
        y = b.section(n + 1, section, y + SECTION_GAP, shots, framed)?;
    }
    // Shorter links first: they take the lanes nearest the screens, longer ones
    // run outside them, so links never cross.
    let at_screen = |name: &str| {
        screens(plan)
            .iter()
            .position(|s| s.name == name)
            .unwrap_or(0)
    };
    let mut order: Vec<usize> = (0..plan.links.len()).collect();
    order.sort_by_key(|&i| {
        let l = &plan.links[i];
        at_screen(&l.from).abs_diff(at_screen(&l.to))
    });
    for i in order {
        b.link(i, &plan.links[i], shots)?;
    }
    Ok((b, y))
}

pub fn build(
    scene: &mut Scene,
    plan: &SpecPlan,
    shots: &HashMap<String, ShotData>,
) -> Result<Report> {
    validate(plan)?;
    // Wording is checked but never blocks the build: a rewrite of the whole plan
    // costs far more than a note to improve.
    let wording: Vec<String> = std::iter::once(&plan.context)
        .chain(plan.sections.iter().map(|s| &s.text))
        .chain(
            plan.sections
                .iter()
                .flat_map(|s| &s.screens)
                .flat_map(|sc| sc.notes.iter().map(|n| &n.lines)),
        )
        .cloned()
        .chain(
            plan.sections
                .iter()
                .flat_map(|s| &s.screens)
                .flat_map(|sc| {
                    let fields = sc.new_fields.iter().map(|f| {
                        [
                            &f.required,
                            &f.default,
                            &f.invisible,
                            &f.readonly,
                            &f.domain,
                            &f.compute,
                            &f.extra,
                        ]
                        .into_iter()
                        .flatten()
                        .cloned()
                        .collect::<Vec<_>>()
                    });
                    let buttons = sc.new_buttons.iter().map(|b| {
                        [&b.invisible, &b.action]
                            .into_iter()
                            .flatten()
                            .cloned()
                            .chain(b.lines.iter().cloned())
                            .collect::<Vec<_>>()
                    });
                    fields.chain(buttons).collect::<Vec<_>>()
                }),
        )
        .flat_map(|lines| {
            lines
                .iter()
                .filter_map(|l| {
                    plain(std::slice::from_ref(l))
                        .err()
                        .map(|e| format!("{e:#}"))
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let old = scene.tagged(TAG);
    if !old.is_empty() {
        scene.delete(&old)?;
    }
    // Passes on a copy learn where things land: the first how wide each screen's
    // left column is (stacked screens then line up), the second, lined up, which
    // side each link takes and where it enters a screen. The real one keeps notes
    // off those spots.
    let probe = |hints: Hints| -> Result<Hints> {
        let mut copy = scene.clone();
        let (b, _) = draw(&mut copy, plan, shots, hints, 0.0)?;
        Ok(b.learnt)
    };
    let mut aligned = Hints::default();
    let first = probe(Hints::default())?;
    // Every stacked screen of the spec, whatever its section, lines up, so links
    // between sections also find the margin free.
    let stacked: Vec<&Screen> = plan
        .sections
        .iter()
        .filter(|s| !s.horizontal)
        .flat_map(|s| &s.screens)
        .collect();
    let widest = stacked
        .iter()
        .filter_map(|sc| first.left.get(&sc.name))
        .copied()
        .fold(0.0, f64::max);
    for sc in stacked {
        aligned.left.insert(sc.name.clone(), widest);
    }
    let second = probe(aligned.clone())?;
    let hints = Hints {
        left: aligned.left,
        legs: second.legs,
        sides: second.sides,
    };
    let (mut b, mut y) = draw(scene, plan, shots, hints, 0.0)?;
    if !plan.tests.is_empty() {
        y = b.text("Test cases", 0.0, y + SECTION_GAP, HEADING, None) + 12.0;
        let lines: Vec<String> = plan
            .tests
            .iter()
            .enumerate()
            .map(|(i, t)| format!("[ ] {}. {}", i + 1, t.trim()))
            .collect();
        b.text(&lines.join("\n"), 0.0, y, BODY, None);
    }
    for id in b.made.clone() {
        b.scene.tag(&id, TAG)?;
    }
    ensure!(b.missing.is_empty(), "Not built: {}", b.missing.join(" "));
    b.check_layout();
    for id in &b.made {
        let hits = b.scene.overlapping(id);
        if !hits.is_empty() {
            b.warnings.push(format!(
                "{id} overlaps {}: shorten that text.",
                hits.join(", ")
            ));
        }
    }
    let mut warnings = wording;
    warnings.extend(b.warnings);
    Ok(Report {
        elements: b.made.len(),
        warnings,
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// A note to place around a screenshot.
struct Placed {
    text: String,
    area: Option<anchors::Area>,
    outline: bool,
    color: Color,
    side: Side,
    width: f64,
    height: f64,
    /// A header note moved to a side column: its arrow still ends on the top of
    /// the button, not across the header.
    spilled: bool,
}

impl Placed {
    /// The side is the one nearest to what the note points at (or the one asked
    /// for): header buttons get their note above, list columns below, fields left or
    /// right, so arrows stay short and do not cross.
    fn new(
        text: String,
        area: Option<anchors::Area>,
        outline: bool,
        color: Color,
        asked: Option<NoteSide>,
        pw: f64,
        ph: f64,
    ) -> Self {
        let side = match (asked, area) {
            (Some(NoteSide::Left), _) => Side::Left,
            (Some(NoteSide::Right), _) => Side::Right,
            (_, None) => Side::Right,
            (_, Some(a)) => {
                let (rx, ry) = ((a.x + a.w / 2.0) / pw, (a.y + a.h / 2.0) / ph);
                if ry < 0.2 {
                    Side::Top
                } else if ry > 0.8 {
                    Side::Bottom
                } else if rx < 0.4 {
                    Side::Left
                } else {
                    Side::Right
                }
            }
        };
        let width = text_width(&text, BODY);
        let height = text.lines().count().max(1) as f64 * LINE;
        Self {
            text,
            area,
            outline,
            color,
            side,
            width,
            height,
            spilled: false,
        }
    }

    fn center(&self) -> Option<(f64, f64)> {
        self.area.map(|a| (a.x + a.w / 2.0, a.y + a.h / 2.0))
    }

    /// Rows are read left to right, columns top to bottom; notes about nothing last.
    fn order(&self) -> f64 {
        match (self.center(), self.side) {
            (None, _) => f64::INFINITY,
            (Some((cx, _)), Side::Top | Side::Bottom) => cx,
            (Some((_, cy)), _) => cy,
        }
    }
}

/// A box on the canvas: x, y, width, height.
type Rect = (f64, f64, f64, f64);
/// A straight line on the canvas, from one point to another.
type Segment = ((f64, f64), (f64, f64));

/// Whether the straight line a-b passes through the box grown by `margin`.
fn crosses(a: (f64, f64), b: (f64, f64), r: Rect, margin: f64) -> bool {
    (1..50).any(|i| {
        let t = f64::from(i) / 50.0;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        x > r.0 - margin && x < r.0 + r.2 + margin && y > r.1 - margin && y < r.1 + r.3 + margin
    })
}

/// Room kept around a text or note an arrow must not touch.
const CLEARANCE: f64 = 4.0;

/// The open pop-up `a` is on, if any.
fn dialog_around(map: &[crate::browser::Element], a: anchors::Area) -> Option<anchors::Area> {
    map.iter()
        .find(|e| e.kind == "dialog" && e.name == "dialog")
        .filter(|d| {
            a.x >= d.x - 1.0
                && a.y >= d.y - 1.0
                && a.x + a.w <= d.x + d.w + 1.0
                && a.y + a.h <= d.y + d.h + 1.0
        })
        .map(|d| anchors::Area {
            x: d.x,
            y: d.y,
            w: d.w,
            h: d.h,
        })
}

/// How far (canvas units) a note above the screenshot may slide sideways from the
/// button it points at before its arrow would cut across the screen.
const MAX_TOP_DRIFT: f64 = 400.0;

/// Many header buttons with notes do not fit in one row above the screenshot: the
/// later ones would slide far from their button and their arrows cut across the
/// screen. Those go to the nearest side column instead, level with the header.
fn spill_crowded_top_notes(notes: &mut [Placed], scale: f64) {
    let mut top: Vec<usize> = (0..notes.len())
        .filter(|&i| notes[i].side == Side::Top && notes[i].area.is_some())
        .collect();
    top.sort_by(|&a, &b| notes[a].order().total_cmp(&notes[b].order()));
    let mut next = f64::NEG_INFINITY;
    for i in top {
        let n = &mut notes[i];
        let cx = n.center().map_or(0.0, |c| c.0);
        let ideal = cx * scale - n.width / 2.0;
        let nx = ideal.max(next);
        if nx - ideal > MAX_TOP_DRIFT {
            // The ones that do not fit are the right-most: from the right side
            // their arrows pass over no other button.
            n.side = Side::Right;
            n.spilled = true;
        } else {
            next = nx + n.width + 30.0;
        }
    }
}

/// An empty spot inside the screenshot next to `element` (right, below, left or
/// above it) where a note of `size` covers nothing on the screen nor another note;
/// with the side of the element the note is on.
fn free_spot(
    element: (f64, f64, f64, f64),
    (w, h): (f64, f64),
    image: (f64, f64, f64, f64),
    obstacles: &[(f64, f64, f64, f64)],
    taken: &[(f64, f64, f64, f64)],
    arrows: &[Segment],
    corridors: &[Rect],
) -> Option<((f64, f64), Side)> {
    let (ex, ey, ew, eh) = element;
    let gap = 40.0;
    // Level with the element first, then shifted up or down by a note's height.
    let mut candidates = Vec::new();
    for shift in [0.0, -1.0, 1.0, -2.0, 2.0] {
        let y = ey + eh / 2.0 - h / 2.0 + shift * (h + 12.0);
        candidates.push(((ex + ew + gap, y), Side::Right));
        candidates.push(((ex - gap - w, y), Side::Left));
    }
    candidates.push(((ex, ey + eh + gap), Side::Bottom));
    candidates.push(((ex, ey - gap - h), Side::Top));
    let hits = |r: &(f64, f64, f64, f64), (x, y): (f64, f64)| {
        let m = 6.0;
        x < r.0 + r.2 + m && x + w > r.0 - m && y < r.1 + r.3 + m && y + h > r.1 - m
    };
    candidates.into_iter().find(|&((x, y), side)| {
        // Where its arrow will end: the element's edge on the note's side.
        let tip = match side {
            Side::Right => (ex + ew, ey + eh / 2.0),
            Side::Left => (ex, ey + eh / 2.0),
            Side::Bottom => (ex + ew / 2.0, ey + eh),
            Side::Top => (ex + ew / 2.0, ey),
        };
        x >= image.0 + 8.0
            && y >= image.1 + 8.0
            && x + w <= image.0 + image.2 - 8.0
            && y + h <= image.1 + image.3 - 8.0
            && !obstacles.iter().any(|r| hits(r, (x, y)))
            && !taken.iter().any(|r| hits(r, (x, y)))
            // Not on an arrow already drawn, and its own arrow over no other note.
            && !arrows.iter().any(|&(a, b)| crosses(a, b, (x, y, w, h), CLEARANCE))
            && {
                let own = ((x + w / 2.0, y + h / 2.0), tip);
                !taken.iter().any(|r| crosses(own.0, own.1, *r, CLEARANCE))
                    && !corridors.iter().any(|r| crosses(own.0, own.1, *r, 0.0))
                    && crossing_arrows(
                        &std::iter::once(vec![own.0, own.1])
                            .chain(arrows.iter().map(|a| vec![a.0, a.1]))
                            .collect::<Vec<_>>(),
                    )
                    .is_empty()
            }
    })
}

/// The screenshot's size in its own pixels (the PNG header).
fn shot_size(shot: &ShotData) -> (f64, f64) {
    let at = |i: usize| {
        shot.png
            .get(i..i + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64)
            .filter(|v| *v > 0.0)
            .unwrap_or(1.0)
    };
    (at(16), at(20))
}

/// What a first layout pass learns, for the real one: how far right each stacked
/// screen goes (the widest left column of its section), where each link enters
/// or leaves a screen (notes keep clear of those spots), and the side each link
/// took.
#[derive(Default, Clone)]
struct Hints {
    /// Screen name -> width kept for notes on its left.
    left: HashMap<String, f64>,
    /// Screen name -> (side, y on the screenshot in canvas units from its top).
    legs: HashMap<String, Vec<(Side, f64)>>,
    /// Link index -> (down the left margin?, in an outer lane beyond the notes?).
    sides: HashMap<usize, (bool, bool)>,
}

struct Builder<'a> {
    scene: &'a mut Scene,
    made: Vec<String>,
    /// Screen name -> its image element.
    images: HashMap<String, String>,
    warnings: Vec<String>,
    /// How many elements took a colour so far.
    painted: usize,
    /// New things that are not on their screenshot: the build stops on them.
    missing: Vec<String>,
    /// Notes put on purpose inside a screenshot's empty space.
    placed_inside: Vec<String>,
    /// New models: prototype name -> how the spec names it.
    new_models: HashMap<String, String>,
    /// Vertical runs taken by link arrows, (x, y_top, y_bottom): the next link
    /// takes its own lane so arrows never run on top of each other.
    lanes: Vec<(f64, f64, f64)>,
    /// Points where link arrows start or end, so two links on one element leave it
    /// apart.
    ports: Vec<(f64, f64)>,
    /// Where notes' arrows end: a link entering the same screen keeps off their
    /// height, so it does not run into them.
    rows: Vec<(f64, f64, f64)>,
    /// From the first pass (empty during it).
    hints: Hints,
    /// What this pass learns, for the next.
    learnt: Hints,
}

/// How far a link may run inside a screen to reach its element; farther, it stops
/// at the screen's border, level with the outlined element.
const MAX_LINK_INSIDE: f64 = 150.0;

/// How far apart two arrows running side by side are.
const LANE_GAP: f64 = 22.0;

impl Builder<'_> {
    /// A free x for a vertical run from y0 to y1: from `x`, stepping by `step`
    /// (outward from the screens), until no other link runs there and no text is
    /// crossed. `limit` keeps a run between two screens inside their gap.
    fn free_lane(&self, x: f64, step: f64, y0: f64, y1: f64, limit: Option<f64>) -> f64 {
        let (y0, y1) = (y0.min(y1), y0.max(y1));
        let texts: Vec<(f64, f64, f64, f64)> = self
            .made
            .iter()
            .filter(|id| self.scene.is_text(id))
            .filter_map(|id| self.scene.bounds(std::slice::from_ref(id)))
            .collect();
        let free = |x: f64| {
            !self
                .lanes
                .iter()
                .any(|l| (l.0 - x).abs() < LANE_GAP - 2.0 && l.1 < y1 && y0 < l.2)
                && !texts
                    .iter()
                    .any(|t| x > t.0 - 6.0 && x < t.0 + t.2 + 6.0 && t.1 < y1 && y0 < t.1 + t.3)
        };
        let mut lane = x;
        for _ in 0..40 {
            if limit.is_some_and(|l| (lane - l) * step.signum() > 0.0) {
                break;
            }
            if free(lane) {
                return lane;
            }
            lane += step;
        }
        // No room: at least do not sit on another link.
        let mut lane = x;
        while self
            .lanes
            .iter()
            .any(|l| (l.0 - lane).abs() < LANE_GAP - 2.0 && l.1 < y1 && y0 < l.2)
        {
            lane += step;
        }
        lane
    }

    /// `p`, moved down (then up) until no other link starts or ends there.
    /// `up`: the link comes from (or goes) above, so moving up keeps its lane off
    /// a note's arrow ending at the same height.
    fn free_port(&mut self, p: (f64, f64), up: bool) -> (f64, f64) {
        let used = |q: (f64, f64)| {
            self.ports
                .iter()
                .any(|u| (u.0 - q.0).abs() < 12.0 && (u.1 - q.1).abs() < 8.0)
                || self
                    .rows
                    .iter()
                    .any(|u| (u.0 - q.0).abs() < 700.0 && q.1 > u.1 - 8.0 && q.1 < u.2 + 8.0)
        };
        let sign = if up { -1.0 } else { 1.0 };
        let port = (0..=8)
            .chain((1..=8).map(|i| -i))
            .map(|i| (p.0, p.1 + sign * 10.0 * f64::from(i)))
            .find(|q| !used(*q))
            .unwrap_or(p);
        self.ports.push(port);
        port
    }

    /// The points of every arrow made so far, on the canvas.
    fn arrow_paths(&self) -> Vec<Vec<(f64, f64)>> {
        let doc: serde_json::Value =
            serde_json::from_str(&self.scene.to_json()).unwrap_or_default();
        doc["elements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["type"] == "arrow" && e["isDeleted"] != true)
            .filter(|e| self.made.iter().any(|m| e["id"] == m.as_str()))
            .map(|e| {
                let (x, y) = (
                    e["x"].as_f64().unwrap_or(0.0),
                    e["y"].as_f64().unwrap_or(0.0),
                );
                e["points"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|q| {
                        (
                            x + q[0].as_f64().unwrap_or(0.0),
                            y + q[1].as_f64().unwrap_or(0.0),
                        )
                    })
                    .collect()
            })
            .collect()
    }

    /// The colour of the next element.
    fn next_color(&mut self) -> Color {
        self.painted += 1;
        PALETTE[(self.painted - 1) % PALETTE.len()]
    }

    /// Write text at (x, y); returns the y below it.
    fn text(&mut self, content: &str, x: f64, y: f64, size: f64, color: Option<Color>) -> f64 {
        let id = self.scene.add_text(content, at(x, y), Some(size), color);
        self.made.push(id.clone());
        self.bottom(&id)
    }

    fn bottom(&self, id: &str) -> f64 {
        self.scene
            .bounds(&[id.to_string()])
            .map(|(_, y, _, h)| y + h)
            .unwrap_or_default()
    }

    fn section(
        &mut self,
        n: usize,
        section: &Section,
        top: f64,
        shots: &HashMap<String, ShotData>,
        framed: bool,
    ) -> Result<f64> {
        let first = self.made.len();
        let mut y = self.text(&format!("{n}. {}", section.title), 0.0, top, HEADING, None) + 12.0;
        if let Some(note) = &section.note {
            y = self.text(note, 0.0, y, BODY, Some(Color::Yellow)) + 12.0;
        }
        if !section.text.is_empty() {
            y = self.text(&section.text.join("\n"), 0.0, y, BODY, None) + 12.0;
        }
        y += 20.0;
        let mut x = 0.0;
        let mut bottom = y;
        for screen in &section.screens {
            let width = if section.horizontal {
                SIDE_SCREEN_WIDTH
            } else {
                SCREEN_WIDTH
            };
            let shot = shots.get(&screen.name).ok_or_else(|| {
                anyhow::anyhow!("There is no screenshot for screen \"{}\".", screen.name)
            })?;
            let (right, end) = self.screen(screen, shot, x, y, width)?;
            bottom = bottom.max(end);
            if section.horizontal {
                x = right + BLOCK_GAP;
            } else {
                y = end + BLOCK_GAP;
            }
        }
        let ids = self.made[first..].to_vec();
        let (bx, by, bw, bh) = self.scene.bounds(&ids).unwrap_or((0.0, top, 0.0, 0.0));
        // A frame only tells requirements apart: one requirement needs none.
        if !framed {
            return Ok(by + bh);
        }
        let panel = self.scene.add_outline((
            bx - PANEL_PADDING,
            by - PANEL_PADDING,
            bw + 2.0 * PANEL_PADDING,
            bh + 2.0 * PANEL_PADDING,
        ));
        self.made.push(panel);
        Ok(by + bh + PANEL_PADDING)
    }

    fn screen(
        &mut self,
        screen: &Screen,
        shot: &ShotData,
        x: f64,
        mut y: f64,
        width: f64,
    ) -> Result<(f64, f64)> {
        let first = self.made.len();
        let (pw, ph) = shot_size(shot);
        let scale = width / pw;
        // What each note says and points at, in screenshot pixels.
        let mut notes: Vec<Placed> = Vec::new();
        for f in &screen.new_fields {
            let (text, area) = self.field_spot(screen, shot, f);
            let color = self.next_color();
            notes.push(Placed::new(text, area, true, color, None, pw, ph));
        }
        for nb in &screen.new_buttons {
            let area = anchors::locate(&shot.map, &format!("button:{}", nb.label)).ok();
            if area.is_none() {
                self.missing.push(format!(
                    "{}: the new button \"{}\" is not on the screenshot (check its `after` button and the screen's `model`).",
                    screen.name, nb.label
                ));
            }
            let text = button_note(nb);
            let color = self.next_color();
            notes.push(Placed::new(text, area, true, color, None, pw, ph));
        }
        for n in &screen.notes {
            let area = match &n.anchor {
                Some(anchor) => match anchors::locate(&shot.map, anchor) {
                    Ok(a) => Some(a),
                    Err(e) => {
                        self.warnings.push(format!("{}: {e:#}", screen.name));
                        None
                    }
                },
                None => None,
            };
            let color = self.next_color();
            notes.push(Placed::new(
                n.lines.join("\n"),
                area,
                n.outline.unwrap_or(true),
                color,
                n.side,
                pw,
                ph,
            ));
        }
        spill_crowded_top_notes(&mut notes, scale);
        let on = |side: Side| notes.iter().filter(move |n| n.side == side);
        let own_left = on(Side::Left).map(|n| n.width).fold(0.0, f64::max);
        self.learnt.left.insert(screen.name.clone(), own_left);
        // Stacked screens of a section line up on its widest left column, so the
        // margin between them stays free for links.
        let left_width = own_left.max(self.hints.left.get(&screen.name).copied().unwrap_or(0.0));
        let ix = if left_width > 0.0 {
            x + left_width + NOTES_GAP
        } else {
            x
        };
        if let Some(condition) = &screen.condition {
            y = self.text(condition, ix, y, BODY, Some(Color::Yellow)) + 6.0;
        }
        if let Some(caption) = &screen.caption {
            y = self.text(caption, ix, y, BODY, None) + 4.0;
        }
        if let Some(model) = &screen.model {
            let label = self
                .new_models
                .get(model)
                .cloned()
                .unwrap_or_else(|| format!("Model: {model}"));
            y = self.text(&label, ix, y, SMALL, Some(Color::Blue)) + 6.0;
        }
        // Notes about the top of the screen (header buttons, status bar) sit in a row
        // above it, each over what it points at; the screenshot goes below them.
        let top_h = on(Side::Top).map(|n| n.height).fold(0.0, f64::max);
        let iy = if top_h > 0.0 {
            y + top_h + NOTES_GAP
        } else {
            y
        };
        // Header notes moved to a side stack upward from the header: keep room for
        // them so they never reach into the screen above.
        let spilled_h = |left: bool| {
            notes
                .iter()
                .filter(|n| n.spilled && (n.side == Side::Left) == left)
                .map(|n| n.height + 12.0)
                .sum::<f64>()
        };
        let iy = iy.max(y + spilled_h(true).max(spilled_h(false)));
        let image = self.scene.add_image(&shot.png, at(ix, iy), Some(width))?;
        self.scene.set_source(&image, &shot.path)?;
        self.made.push(image.clone());
        self.images.insert(screen.name.clone(), image.clone());
        let (_, iy, iw, ih) = self
            .scene
            .bounds(std::slice::from_ref(&image))
            .expect("just added");
        // Where each note goes: rows above and below, columns left and right, each
        // in the order of what it points at so arrows do not cross.
        notes.sort_by(|a, b| a.order().total_cmp(&b.order()));
        let mut next_x = [x, x]; // [top row, bottom row]
        let mut free = [iy, iy]; // [right column, left column]
                                 // Header notes moved to the right side: the right-most button's note lowest,
                                 // each one further left above it, so their arrows do not cross.
        let mut spill_y: HashMap<usize, f64> = HashMap::new();
        let mut spilled: Vec<usize> = (0..notes.len()).filter(|&i| notes[i].spilled).collect();
        spilled.sort_by(|&a, &b| {
            let cx = |i: usize| notes[i].center().map_or(0.0, |c| c.0);
            cx(b).total_cmp(&cx(a))
        });
        let mut above = f64::INFINITY;
        for i in spilled {
            let n = &notes[i];
            let want = n.area.map_or(iy, |a| iy + a.y * scale) - n.height - 8.0;
            let y = want.min(above - n.height - 12.0);
            above = y;
            spill_y.insert(i, y);
        }
        let mut bends = [0usize; 2];
        let legs = self
            .hints
            .legs
            .get(&screen.name)
            .cloned()
            .unwrap_or_default();
        // A pop-up Odoo could not open is drawn beside the screenshot instead, at the
        // top of the right column.
        let failed = shot
            .problems
            .iter()
            .any(|p| matches!(p, ShotProblem::PopupFailed { .. }));
        if let Some(popup) = screen
            .scenario
            .as_ref()
            .and_then(|sc| sc.popup.as_ref())
            .filter(|_| failed)
        {
            let buttons = if popup.buttons.is_empty() {
                "[ Ok ]".to_string()
            } else {
                popup
                    .buttons
                    .iter()
                    .map(|b| format!("[ {b} ]"))
                    .collect::<Vec<_>>()
                    .join("   ")
            };
            let content = format!("{}\n\n{}\n\n{buttons}", popup.title, popup.message);
            let (px, py) = (ix + iw + NOTES_GAP, iy);
            let id = self
                .scene
                .add_text(&content, at(px + 20.0, py + 20.0), Some(BODY), None);
            self.made.push(id.clone());
            let (_, _, w, h) = self
                .scene
                .bounds(std::slice::from_ref(&id))
                .unwrap_or_default();
            let frame = self.scene.add_outline((px, py, w + 40.0, h + 40.0));
            self.made.push(frame);
            free[0] = py + h + 40.0 + 24.0;
        }
        let mut bottom = iy + ih;
        let bottom_y = iy + ih + NOTES_GAP;
        // What is on the screenshot, in canvas units: a note put inside it must not
        // cover any of it, nor another note.
        let on_canvas =
            |a: anchors::Area| (ix + a.x * scale, iy + a.y * scale, a.w * scale, a.h * scale);
        let obstacles: Vec<(f64, f64, f64, f64)> = shot
            .map
            .iter()
            .filter(|e| e.w > 0.0)
            .map(|e| {
                on_canvas(anchors::Area {
                    x: e.x,
                    y: e.y,
                    w: e.w,
                    h: e.h,
                })
            })
            .collect();
        let mut taken: Vec<(f64, f64, f64, f64)> = Vec::new();
        let mut inside_arrows: Vec<((f64, f64), (f64, f64))> = Vec::new();
        // Where the arrows of side notes will run (from their element out to the
        // screenshot's edge): a note put inside the screenshot keeps out of them.
        let corridors: Vec<Option<(f64, f64, f64, f64)>> = notes
            .iter()
            .map(|n| {
                let e = on_canvas(n.area?);
                match n.side {
                    Side::Right => Some((e.0 + e.2, e.1, ix + iw - (e.0 + e.2), e.3)),
                    Side::Left => Some((ix, e.1, e.0 - ix, e.3)),
                    _ => None,
                }
            })
            .collect();
        for (i, n) in notes.iter().enumerate() {
            let (cx, cy) = n
                .center()
                .map_or((0.0, 0.0), |(cx, cy)| (ix + cx * scale, iy + cy * scale));
            // When its side is crowded (the note would land far from what it points
            // at), an empty spot inside the screenshot next to the element is better.
            let crowded = n.area.is_some()
                && match n.side {
                    // A row above or below can always grow sideways.
                    Side::Top | Side::Bottom => false,
                    Side::Right => free[0] - (cy - LINE / 2.0) > 60.0,
                    Side::Left => free[1] - (cy - LINE / 2.0) > 60.0,
                };
            let others: Vec<(f64, f64, f64, f64)> = corridors
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .filter_map(|(_, c)| *c)
                .collect();
            let inside = n.area.filter(|_| crowded).and_then(|a| {
                free_spot(
                    on_canvas(a),
                    (n.width, n.height),
                    (ix, iy, iw, ih),
                    &obstacles
                        .iter()
                        .chain(others.iter())
                        .copied()
                        .collect::<Vec<_>>(),
                    &taken,
                    &inside_arrows,
                    &others,
                )
            });
            // Else the other side, when it has room level with the element (the left
            // one only when it exists, so it never reaches into a neighbour screen).
            let room = |col: usize| free[col] - (cy - LINE / 2.0) <= 60.0;
            let side = match (inside, n.side) {
                (Some((_, side)), _) => side,
                (None, Side::Right) if crowded && room(1) && n.width <= left_width => Side::Left,
                (None, Side::Left) if crowded && room(0) => Side::Right,
                (None, side) => side,
            };
            let (nx, ny) = if let Some(((x, y), _)) = inside {
                taken.push((x, y, n.width, n.height));
                if let Some(a) = n.area {
                    let e = on_canvas(a);
                    let tip = match side {
                        Side::Right => (e.0 + e.2, e.1 + e.3 / 2.0),
                        Side::Left => (e.0, e.1 + e.3 / 2.0),
                        Side::Bottom => (e.0 + e.2 / 2.0, e.1 + e.3),
                        Side::Top => (e.0 + e.2 / 2.0, e.1),
                    };
                    inside_arrows.push(((x + n.width / 2.0, y + n.height / 2.0), tip));
                }
                (x, y)
            } else {
                match side {
                    Side::Top | Side::Bottom => {
                        let row = usize::from(side == Side::Bottom);
                        let nx = (cx - n.width / 2.0).max(next_x[row]);
                        next_x[row] = nx + n.width + 30.0;
                        let ny = if row == 0 {
                            iy - NOTES_GAP - n.height
                        } else {
                            bottom_y
                        };
                        (nx, ny)
                    }
                    Side::Left | Side::Right => {
                        let col = usize::from(side == Side::Left);
                        let ny = match n.area {
                            // A header note: above the button's top, so its arrow
                            // runs over the header, not through it.
                            Some(a) if n.spilled => spill_y
                                .get(&i)
                                .copied()
                                .unwrap_or(iy + a.y * scale - n.height - 8.0),
                            Some(_) => (cy - LINE / 2.0).max(free[col]),
                            None => free[col],
                        };
                        // Off the spots where links enter this screen on this side.
                        let mut ny = ny;
                        while let Some(leg) = legs
                            .iter()
                            .filter(|(s, _)| *s == side)
                            .map(|(_, y)| iy + y)
                            .find(|y| *y > ny - 10.0 && *y < ny + n.height + 10.0)
                        {
                            ny = leg + 12.0;
                        }
                        free[col] = free[col].max(ny + n.height + 16.0);
                        let nx = if col == 1 {
                            ix - NOTES_GAP - n.width
                        } else {
                            ix + iw + NOTES_GAP
                        };
                        (nx, ny)
                    }
                }
            };
            let id = self
                .scene
                .add_text(&n.text, at(nx, ny), Some(BODY), Some(n.color));
            self.made.push(id.clone());
            if inside.is_some() {
                self.placed_inside.push(id.clone());
            }
            bottom = bottom.max(self.bottom(&id));
            let Some(a) = n.area else { continue };
            // Something on a pop-up: the arrow stops at the pop-up's border, level
            // with it, instead of crossing the pop-up (it is outlined anyway).
            let edge = dialog_around(&shot.map, a).unwrap_or(a);
            let (tx, ty) = match side {
                _ if n.spilled => (a.x + a.w / 2.0, a.y),
                Side::Top => (a.x + a.w / 2.0, edge.y),
                Side::Bottom => (a.x + a.w / 2.0, edge.y + edge.h),
                Side::Left => (edge.x, a.y + a.h / 2.0),
                Side::Right => (edge.x + edge.w, a.y + a.h / 2.0),
            };
            let tip = Target::OnImage {
                image: image.clone(),
                x: tx,
                y: ty,
            };
            // A note in a side column pushed below its element (others took the
            // spot level with it): out level with its first line, along its own
            // lane in the gap, then in level with the element. The first pushed
            // note's lane is nearest the notes, so the arrows never cross.
            let (_, tip_y) = self.on_image(&image, tx, ty)?;
            let first_line = ny + LINE / 2.0;
            let pushed = inside.is_none()
                && !n.spilled
                && matches!(side, Side::Left | Side::Right)
                && (first_line - tip_y).abs() > 12.0;
            let via = if pushed {
                let col = usize::from(side == Side::Left);
                let k = bends[col] as f64;
                bends[col] += 1;
                let step = (NOTES_GAP - 16.0) / 6.0;
                let lane = if side == Side::Right {
                    (nx - 8.0 - k * step).max(ix + iw + 6.0)
                } else {
                    (nx + n.width + 8.0 + k * step).min(ix - 6.0)
                };
                vec![(lane, first_line), (lane, tip_y)]
            } else {
                Vec::new()
            };
            self.made
                .push(self.scene.add_pointer_via(&id, &via, &tip, Some(n.color))?);
            // Links ending on the same element keep off this arrow's height.
            let (tip_x, _) = self.on_image(&image, tx, ty)?;
            let turn = via.first().map_or(tip_y, |v| v.1);
            self.rows.push((tip_x, tip_y.min(turn), tip_y.max(turn)));
            if n.outline {
                let corner = Target::OnImage {
                    image: image.clone(),
                    x: a.x - 4.0,
                    y: a.y - 4.0,
                };
                self.made.push(self.scene.add_highlight(
                    &corner,
                    (a.w + 8.0, a.h + 8.0),
                    Some(n.color),
                )?);
            }
        }
        let right = self
            .scene
            .bounds(&self.made[first..])
            .map_or(0.0, |(bx, _, bw, _)| bx + bw);
        Ok((right, bottom))
    }

    /// Where a new field is on the screenshot (its real place once prototyped, else
    /// the field it goes next to) and its note.
    fn field_spot(
        &mut self,
        screen: &Screen,
        shot: &ShotData,
        field: &NewField,
    ) -> (String, Option<anchors::Area>) {
        let found = ["row", "column"]
            .iter()
            .flat_map(|k| {
                [
                    format!("{k}:{}", field.technical),
                    format!("{k}:{}", proto_name(&field.technical)),
                ]
            })
            .find_map(|a| anchors::locate(&shot.map, &a).ok());
        let mut text = field_note(field);
        if let Some(real) = found {
            return (text, Some(real));
        }
        // A field the prototype could make must really be on the screenshot: never
        // outline something else in its place.
        let kind = field.field_type.split([' ', '(']).next().unwrap_or("");
        if crate::proto::can_make(&kind.to_lowercase()) {
            self.missing.push(format!(
                "{}: the new field \"{}\" is not on the screenshot (check its `near` field and the screen's `model`).",
                screen.name, field.label
            ));
            return (text, None);
        }
        // One that cannot be made as data (a one2many): point at the field it goes
        // next to.
        match anchors::locate(&shot.map, &format!("field:{}", field.near))
            .or_else(|_| anchors::locate(&shot.map, &format!("label:{}", field.near)))
            .or_else(|_| anchors::locate(&shot.map, &field.near))
        {
            Ok(near) => {
                let place = if field.place == Some(FieldPlace::Right) {
                    "right of"
                } else {
                    "below"
                };
                text.push_str(&format!("\n(goes {place} this field)"));
                (text, Some(near))
            }
            Err(e) => {
                self.warnings.push(format!(
                    "{}: new field {}: {e:#}",
                    screen.name, field.technical
                ));
                (text, None)
            }
        }
    }

    fn link(&mut self, index: usize, link: &Link, shots: &HashMap<String, ShotData>) -> Result<()> {
        let (Some(from), Some(to)) = (
            self.images.get(&link.from).cloned(),
            self.images.get(&link.to).cloned(),
        ) else {
            bail!(
                "The link from \"{}\" to \"{}\" names an unknown screen.",
                link.from,
                link.to
            );
        };
        let color = self.next_color();
        // Screen to screen (no element named): dashed, routed like the others so
        // it never cuts across notes.
        let whole = link.from_anchor.is_none() && link.to_anchor.is_none();
        // From an element of one screen (the button clicked, a field copied) to the
        // next screen or to an element of it (the status, the field filled): both are
        // outlined and the arrow runs from one to the other, as in a mapping.
        let rect =
            |this: &Self, image: &str| this.scene.bounds(&[image.to_string()]).unwrap_or_default();
        let (fx, fy, fw, fh) = rect(self, &from);
        let (tx, ty, tw, th) = rect(self, &to);
        let spot = |this: &mut Self,
                    image: &str,
                    screen: &str,
                    anchor: Option<&str>|
         -> Result<Option<(f64, f64, f64, f64)>> {
            let Some(name) = anchor else { return Ok(None) };
            let Some(a) = shots
                .get(screen)
                .and_then(|s| anchors::locate(&s.map, name).ok())
            else {
                this.warnings.push(format!(
                    "The link {} -> {}: \"{name}\" is not on screen {screen}, so it goes to the screen itself: point it at something listed there.",
                    link.from, link.to
                ));
                return Ok(None);
            };
            let corner = Target::OnImage {
                image: image.to_string(),
                x: a.x - 4.0,
                y: a.y - 4.0,
            };
            let outline = this
                .scene
                .add_highlight(&corner, (a.w + 8.0, a.h + 8.0), Some(color))?;
            this.made.push(outline);
            let (x0, y0) = this.on_image(image, a.x, a.y)?;
            let (x1, y1) = this.on_image(image, a.x + a.w, a.y + a.h)?;
            Ok(Some((x0, y0, x1 - x0, y1 - y0)))
        };
        let start_at = spot(self, &from, &link.from, link.from_anchor.as_deref())?;
        let end_at = spot(self, &to, &link.to, link.to_anchor.as_deref())?;
        let beside = tx >= fx + fw;
        let mid = |r: (f64, f64, f64, f64)| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        let (start, end) = if beside {
            // Side by side: from the element's right side (or the screen's right edge)
            // to the target's left side (or the next screen's left edge).
            let (sx, sy) = start_at.map_or((fx + fw + 6.0, fy + fh / 2.0), |r| {
                if fx + fw - (r.0 + r.2) > MAX_LINK_INSIDE {
                    (fx + fw + 6.0, mid(r).1)
                } else {
                    (r.0 + r.2 + 4.0, mid(r).1)
                }
            });
            let (ex, ey) = end_at.map_or((tx - 6.0, sy.clamp(ty, ty + th)), |r| {
                if r.0 - tx > MAX_LINK_INSIDE {
                    (tx - 6.0, mid(r).1)
                } else {
                    (r.0 - 4.0, mid(r).1)
                }
            });
            let ((sx, sy), (ex, ey)) = (
                self.free_port((sx, sy), ey < sy),
                self.free_port((ex, ey), sy < ey),
            );
            // Notes keep off where it leaves one screen and enters the next.
            self.learnt
                .legs
                .entry(link.from.clone())
                .or_default()
                .push((Side::Right, sy - fy));
            self.learnt
                .legs
                .entry(link.to.clone())
                .or_default()
                .push((Side::Left, ey - ty));
            (Target::Point(sx, sy), Target::Point(ex, ey))
        } else {
            // One below the other: from the element's bottom to the target's top.
            let (sx, sy) = start_at.map_or((fx + fw / 2.0, fy + fh + 6.0), |r| {
                (mid(r).0, r.1 + r.3 + 4.0)
            });
            let (ex, ey) =
                end_at.map_or((sx.clamp(tx, tx + tw), ty - 6.0), |r| (mid(r).0, r.1 - 4.0));
            (Target::Point(sx, sy), Target::Point(ex, ey))
        };
        // A screenshot between the two would be crossed: go around, below them all.
        let resolve = |t: &Target| match t {
            Target::Point(x, y) => (*x, *y),
            Target::OnImage { .. } => (0.0, 0.0),
        };
        let (p, q) = (resolve(&start), resolve(&end));
        let others: Vec<(f64, f64, f64, f64)> = self
            .images
            .values()
            .filter(|id| **id != from && **id != to)
            .filter_map(|id| self.scene.bounds(std::slice::from_ref(id)))
            .collect();
        let in_the_way = |r: &(f64, f64, f64, f64)| {
            let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
            let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
            r.0 < x1 && r.0 + r.2 > x0 && r.1 < y1.max(y0 + 1.0) && r.1 + r.3 > y0
        };
        let (arrow, label) = if !others.iter().any(in_the_way) {
            // Out of the first screen into the gap between the two, along it, then
            // into the next: the label sits in the gap, never on a screenshot.
            let (start, end, via, spot) = if beside {
                let centre = (fx + fw + tx) / 2.0;
                let gx = self.free_lane(centre, LANE_GAP, p.1, q.1, Some(tx - 8.0));
                self.lanes.push((gx, p.1.min(q.1), p.1.max(q.1)));
                (
                    start,
                    end,
                    vec![(gx, p.1), (gx, q.1)],
                    (gx + 8.0, (p.1 + q.1) / 2.0),
                )
            } else {
                // One below the other: out sideways to the nearest edge, down the
                // margin, and in sideways to the target, as in the team's specs; it
                // never runs through the middle of a screenshot.
                // Out of an element to the screen's edge; from deep inside the
                // screen, from the edge itself (the element is outlined), so the
                // arrow does not run across the screen.
                let from_img = (fx, fy, fw, fh);
                let to_img = (tx, ty, tw, th);
                let texts: Vec<(f64, f64, f64, f64)> = self
                    .made
                    .iter()
                    .filter(|id| self.scene.is_text(id))
                    .filter_map(|id| self.scene.bounds(std::slice::from_ref(id)))
                    .collect();
                // Where a lane starts: next to the screens (inner), or beyond the
                // notes beside them (outer), so it crosses none of their arrows.
                let lane_from = |left: bool, outer: bool, y0: f64, y1: f64| {
                    let (y0, y1) = (y0.min(y1), y0.max(y1));
                    let beside = texts.iter().filter(|t| t.1 < y1 && t.1 + t.3 > y0);
                    if left {
                        let edge = fx.min(tx);
                        let notes = beside
                            .filter(|t| t.0 + t.2 <= edge)
                            .map(|t| t.0)
                            .fold(edge, f64::min);
                        if outer {
                            notes - 25.0
                        } else {
                            edge - 25.0
                        }
                    } else {
                        let edge = (fx + fw).max(tx + tw);
                        let notes = beside
                            .filter(|t| t.0 >= edge)
                            .map(|t| t.0 + t.2)
                            .fold(edge, f64::max);
                        if outer {
                            notes + 25.0
                        } else {
                            edge + 25.0
                        }
                    }
                };
                let route = |this: &Self, left: bool, outer: bool| {
                    let out = |r: (f64, f64, f64, f64), img: (f64, f64, f64, f64)| {
                        let (edge, inner) = if left {
                            (img.0, r.0)
                        } else {
                            (img.0 + img.2, r.0 + r.2)
                        };
                        let x = if (inner - edge).abs() > MAX_LINK_INSIDE {
                            edge
                        } else {
                            inner
                        };
                        (if left { x - 4.0 } else { x + 4.0 }, mid(r).1)
                    };
                    let sp = start_at
                        .map_or((if left { fx } else { fx + fw }, fy + fh * 0.9), |r| {
                            out(r, from_img)
                        });
                    let ep = end_at.map_or((if left { tx } else { tx + tw }, ty + 20.0), |r| {
                        out(r, to_img)
                    });
                    let step = if left { -LANE_GAP } else { LANE_GAP };
                    let mx =
                        this.free_lane(lane_from(left, outer, sp.1, ep.1), step, sp.1, ep.1, None);
                    (sp, ep, mx)
                };
                // The nearest side next to the screens, unless another way crosses
                // fewer notes and arrows.
                let near_left = start_at.is_none_or(|r| mid(r).0 < fx + fw / 2.0);
                let drawn: Vec<Vec<(f64, f64)>> = self.arrow_paths();
                let hits = |(sp, ep, mx): ((f64, f64), (f64, f64), f64)| {
                    let path = [sp, (mx, sp.1), (mx, ep.1), ep];
                    let through_texts = texts
                        .iter()
                        .filter(|r| path.windows(2).any(|w| crosses(w[0], w[1], **r, CLEARANCE)))
                        .count();
                    let crossed = crossing_arrows(
                        &std::iter::once(path.to_vec())
                            .chain(drawn.iter().cloned())
                            .collect::<Vec<_>>(),
                    )
                    .iter()
                    .filter(|(i, _)| *i == 0)
                    .count();
                    through_texts * 2 + crossed
                };
                let (left, outer) = match self.hints.sides.get(&index) {
                    Some(&way) => way,
                    None => [
                        (near_left, false),
                        (!near_left, false),
                        (near_left, true),
                        (!near_left, true),
                    ]
                    .into_iter()
                    .min_by_key(|&(l, o)| hits(route(self, l, o)))
                    .unwrap_or((near_left, false)),
                };
                self.learnt.sides.insert(index, (left, outer));
                let (sp, ep, _) = route(self, left, outer);
                let (sp, ep) = (
                    self.free_port(sp, ep.1 < sp.1),
                    self.free_port(ep, sp.1 < ep.1),
                );
                let side = if left { Side::Left } else { Side::Right };
                self.learnt
                    .legs
                    .entry(link.from.clone())
                    .or_default()
                    .push((side, sp.1 - fy));
                self.learnt
                    .legs
                    .entry(link.to.clone())
                    .or_default()
                    .push((side, ep.1 - ty));
                let step = if left { -LANE_GAP } else { LANE_GAP };
                let mx = self.free_lane(lane_from(left, outer, sp.1, ep.1), step, sp.1, ep.1, None);
                self.lanes.push((mx, sp.1.min(ep.1), sp.1.max(ep.1)));
                let text_w = link.label.as_deref().map_or(0.0, |t| text_width(t, SMALL));
                let lx = if left { mx - 10.0 - text_w } else { mx + 10.0 };
                (
                    Target::Point(sp.0, sp.1),
                    Target::Point(ep.0, ep.1),
                    vec![(mx, sp.1), (mx, ep.1)],
                    (lx, (sp.1 + ep.1) / 2.0),
                )
            };
            let (arrow, _) = self.scene.add_flow_via(&start, &via, &end, color, None)?;
            let label = link.label.as_deref().map(|text| {
                self.scene
                    .add_text(text, at(spot.0, spot.1), Some(SMALL), Some(color))
            });
            (arrow, label)
        } else {
            // Screens far apart: an arrow round the page reads badly.
            self.warnings.push(format!(
                "The link {} -> {} is not drawn: other screens are between them. Put the two screens one after the other (or side by side with `horizontal`).",
                link.from, link.to
            ));
            return Ok(());
        };
        if whole {
            self.scene.style_line(&arrow, color, true)?;
        }
        self.made.push(arrow);
        self.made.extend(label);
        Ok(())
    }

    /// What a reader would trip over, as warnings to fix: a note covering a
    /// screenshot, an arrow crossing a screenshot it does not point into.
    fn check_layout(&mut self) {
        let doc: serde_json::Value =
            serde_json::from_str(&self.scene.to_json()).unwrap_or_default();
        let els: Vec<&serde_json::Value> = doc["elements"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|e| {
                        e["isDeleted"] != true && self.made.iter().any(|m| e["id"] == m.as_str())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let num = |e: &serde_json::Value, k: &str| e[k].as_f64().unwrap_or(0.0);
        let screens: Vec<(String, (f64, f64, f64, f64))> = self
            .images
            .iter()
            .filter_map(|(name, id)| {
                Some((name.clone(), self.scene.bounds(std::slice::from_ref(id))?))
            })
            .collect();
        let inside = |(x, y): (f64, f64), r: &(f64, f64, f64, f64)| {
            x > r.0 + 2.0 && x < r.0 + r.2 - 2.0 && y > r.1 + 2.0 && y < r.1 + r.3 - 2.0
        };
        let mut found = Vec::new();
        let mut arrows: Vec<Vec<(f64, f64)>> = Vec::new();
        for e in &els {
            match e["type"].as_str() {
                Some("text") => {
                    let text = e["text"].as_str().unwrap_or_default();
                    // Notes put in a screenshot's empty space are there on purpose.
                    if self.placed_inside.iter().any(|id| e["id"] == id.as_str()) {
                        continue;
                    }
                    let (x, y, w, h) =
                        (num(e, "x"), num(e, "y"), num(e, "width"), num(e, "height"));
                    for (name, r) in &screens {
                        if x < r.0 + r.2 && x + w > r.0 && y < r.1 + r.3 && y + h > r.1 {
                            let start: String = text.chars().take(30).collect();
                            found.push(format!("The text \"{start}\" covers screenshot {name}: shorten it, or put the note on the other `side`."));
                        }
                    }
                }
                Some("arrow") => {
                    let (x0, y0) = (num(e, "x"), num(e, "y"));
                    let points: Vec<(f64, f64)> = e["points"]
                        .as_array()
                        .map(|p| {
                            p.iter()
                                .map(|q| {
                                    (
                                        x0 + q[0].as_f64().unwrap_or(0.0),
                                        y0 + q[1].as_f64().unwrap_or(0.0),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    arrows.push(points.clone());
                    let (Some(first), Some(last)) = (points.first(), points.last()) else {
                        continue;
                    };
                    for (name, r) in &screens {
                        if inside(*first, r) || inside(*last, r) {
                            continue;
                        }
                        let crosses = points.windows(2).any(|w| {
                            (1..20).any(|i| {
                                let t = i as f64 / 20.0;
                                inside(
                                    (
                                        w[0].0 + (w[1].0 - w[0].0) * t,
                                        w[0].1 + (w[1].1 - w[0].1) * t,
                                    ),
                                    r,
                                )
                            })
                        });
                        if crosses {
                            found.push(format!("An arrow crosses screenshot {name}: link from a button with `from_anchor`, or put the screens in another order."));
                        }
                    }
                }
                _ => {}
            }
        }
        // Texts, arrows through them, arrows crossing, notes on top of each other.
        let texts: Vec<(&str, String, Rect)> = els
            .iter()
            .filter(|e| e["type"] == "text")
            .map(|e| {
                (
                    e["id"].as_str().unwrap_or_default(),
                    e["text"]
                        .as_str()
                        .unwrap_or_default()
                        .chars()
                        .take(30)
                        .collect(),
                    (num(e, "x"), num(e, "y"), num(e, "width"), num(e, "height")),
                )
            })
            .collect();
        let starts: Vec<&str> = els
            .iter()
            .filter(|e| e["type"] == "arrow")
            .map(|e| e["startBinding"]["elementId"].as_str().unwrap_or_default())
            .collect();
        for (points, own) in arrows.iter().zip(&starts) {
            for (id, text, r) in &texts {
                let inner = (r.0 + 3.0, r.1 + 3.0, r.2 - 6.0, r.3 - 6.0);
                if id != own && points.windows(2).any(|w| crosses(w[0], w[1], inner, 0.0)) {
                    found.push(format!("An arrow runs through the text \"{text}\": move that note (`side`) or point at another element."));
                }
            }
        }
        if !crossing_arrows(&arrows).is_empty() {
            found.push("Two arrows cross: order the notes like what they point at, or set a note's `side`.".to_string());
        }
        for (i, a) in texts.iter().enumerate() {
            for b in &texts[i + 1..] {
                let (p, q) = (a.2, b.2);
                if p.0 < q.0 + q.2 && q.0 < p.0 + p.2 && p.1 < q.1 + q.3 && q.1 < p.1 + p.3 {
                    found.push(format!(
                        "The texts \"{}\" and \"{}\" overlap: shorten one or move it (`side`).",
                        a.1, b.1
                    ));
                }
            }
        }
        if !overlapping_arrows(&arrows).is_empty() {
            found.push("Two arrows run on the same line: point the notes or links at different elements, or set a note's `side`.".to_string());
        }
        found.sort();
        found.dedup();
        self.warnings.extend(found);
    }

    fn on_image(&self, image: &str, x: f64, y: f64) -> Result<(f64, f64)> {
        self.scene.resolve(&Target::OnImage {
            image: image.to_string(),
            x,
            y,
        })
    }
}

/// About how wide a text is drawn at this size.
/// Pairs of arrows (given as their points) that run along each other on the same
/// line for a while, so a reader cannot tell them apart. Crossing is fine.
pub fn overlapping_arrows(arrows: &[Vec<(f64, f64)>]) -> Vec<(usize, usize)> {
    // Straight runs: (vertical?, the fixed coordinate, from, to).
    let runs = |pts: &Vec<(f64, f64)>| -> Vec<(bool, f64, f64, f64)> {
        pts.windows(2)
            .filter_map(|w| {
                let (a, b) = (w[0], w[1]);
                if (a.0 - b.0).abs() < 0.5 {
                    Some((true, a.0, a.1.min(b.1), a.1.max(b.1)))
                } else if (a.1 - b.1).abs() < 0.5 {
                    Some((false, a.1, a.0.min(b.0), a.0.max(b.0)))
                } else {
                    None
                }
            })
            .collect()
    };
    let all: Vec<_> = arrows.iter().map(runs).collect();
    let mut found = Vec::new();
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            let along = all[i].iter().any(|a| {
                all[j].iter().any(|b| {
                    a.0 == b.0 && (a.1 - b.1).abs() < 8.0 && a.3.min(b.3) - a.2.max(b.2) > 20.0
                })
            });
            if along {
                found.push((i, j));
            }
        }
    }
    found
}

/// Pairs of arrows (given as their points) that cross each other.
pub fn crossing_arrows(arrows: &[Vec<(f64, f64)>]) -> Vec<(usize, usize)> {
    let turn = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let cross = |a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)| {
        turn(a, b, c) * turn(a, b, d) < -1e-6 && turn(c, d, a) * turn(c, d, b) < -1e-6
    };
    let mut found = Vec::new();
    for i in 0..arrows.len() {
        for j in i + 1..arrows.len() {
            let hit = arrows[i]
                .windows(2)
                .any(|s| arrows[j].windows(2).any(|t| cross(s[0], s[1], t[0], t[1])));
            if hit {
                found.push((i, j));
            }
        }
    }
    found
}

fn text_width(text: &str, size: f64) -> f64 {
    text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * size * 0.62
}

/// A new field's note, the team's short format: "[NEW] Approver (x_approver),
/// many2one to res.users", then one short line per rule in plain words
/// ("invisible when in Draft", "readonly once Approved").
fn field_note(f: &NewField) -> String {
    let mut lines = vec![format!(
        "[NEW] {} ({}), {}",
        f.label,
        f.technical,
        short_type(&f.field_type)
    )];
    for (key, value) in [
        ("required", &f.required),
        ("default", &f.default),
        ("invisible", &f.invisible),
        ("readonly", &f.readonly),
        ("limited to", &f.domain),
        ("computed as", &f.compute),
        ("", &f.extra),
    ] {
        if let Some(v) = value.as_deref().filter(|v| !v.trim().is_empty()) {
            lines.push(format!("{key} {}", v.trim()).trim().to_string());
        }
    }
    lines.join("\n")
}

/// "many2one (res.users)" -> "many2one to res.users", "Date" -> "date".
fn short_type(field_type: &str) -> String {
    let mut words = field_type.split([' ', '(', ')']).filter(|w| !w.is_empty());
    let kind = words.next().unwrap_or("field").to_lowercase();
    match words.next() {
        Some(model) if kind.ends_with("2one") || kind.ends_with("2many") => {
            format!("{kind} to {model}")
        }
        _ => kind,
    }
}

/// The same for a new button: no method names, they are for the developer's code.
fn button_note(b: &NewButton) -> String {
    let kind = if b.smart { "Smart button" } else { "Button" };
    let mut lines = vec![format!("[NEW] {kind} \"{}\"", b.label)];
    for (key, value) in [("invisible", &b.invisible), ("on click:", &b.action)] {
        if let Some(v) = value.as_deref().filter(|v| !v.trim().is_empty()) {
            lines.push(format!("{key} {}", v.trim()));
        }
    }
    lines.extend(b.lines.iter().cloned());
    lines.join("\n")
}

fn at(x: f64, y: f64) -> Placement {
    Placement {
        x: Some(x),
        y: Some(y),
    }
}
