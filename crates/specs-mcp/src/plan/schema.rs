//! The plan as the assistant writes it, and what building it needs and gives.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::browser::{Element, ShotProblem};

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
    /// Any other word: dropped by [`heal`](super::heal), refused by [`validate`](super::validate).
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
    /// Any other word: dropped by [`heal`](super::heal), refused by [`validate`](super::validate).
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
