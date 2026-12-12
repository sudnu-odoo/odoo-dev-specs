//! Notes around a screenshot: which side each goes, where a crowded one fits, and
//! what a new field or button note says.

use std::collections::HashMap;

use excalidraw::{Color, Rect};

use crate::browser::{Element, Kind};

use super::geometry::{crosses, crossing_arrows, text_width, Segment, CLEARANCE};
use super::layout::{BODY, LINE};
use super::schema::{NewButton, NewField, NoteSide};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// A note to place around a screenshot.
pub(super) struct Placed {
    pub(super) text: String,
    pub(super) area: Option<Rect>,
    pub(super) outline: bool,
    pub(super) color: Color,
    pub(super) side: Side,
    pub(super) width: f64,
    pub(super) height: f64,
    /// A header note moved to a side column: its arrow still ends on the top of
    /// the button, not across the header.
    pub(super) spilled: bool,
}

/// A note to place: what it says, what it points at on the screenshot (in its
/// pixels), whether that is outlined, its colour and the side asked for.
pub(super) struct NoteRequest {
    pub(super) text: String,
    pub(super) area: Option<Rect>,
    pub(super) outline: bool,
    pub(super) color: Color,
    pub(super) asked: Option<NoteSide>,
}

impl Placed {
    /// The side is the one nearest to what the note points at (or the one asked
    /// for): header buttons get their note above, list columns below, fields left or
    /// right, so arrows stay short and do not cross.
    /// `(pw, ph)` is the screenshot's size in its pixels.
    pub(super) fn new(note: NoteRequest, (pw, ph): (f64, f64)) -> Self {
        let NoteRequest {
            text,
            area,
            outline,
            color,
            asked,
        } = note;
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

    pub(super) fn center(&self) -> Option<(f64, f64)> {
        self.area.map(|a| (a.x + a.w / 2.0, a.y + a.h / 2.0))
    }

    /// Rows are read left to right, columns top to bottom; notes about nothing last.
    pub(super) fn order(&self) -> f64 {
        match (self.center(), self.side) {
            (None, _) => f64::INFINITY,
            (Some((cx, _)), Side::Top | Side::Bottom) => cx,
            (Some((_, cy)), _) => cy,
        }
    }
}

/// The open pop-up `a` is on, if any.
pub(super) fn dialog_around(map: &[crate::browser::Element], a: Rect) -> Option<Rect> {
    map.iter()
        .find(|e| e.kind == Kind::Dialog && e.name == "dialog")
        .map(Element::rect)
        .filter(|d| d.contains(&a, 1.0))
}

/// How far (canvas units) a note above the screenshot may slide sideways from the
/// button it points at before its arrow would cut across the screen.
pub(super) const MAX_TOP_DRIFT: f64 = 400.0;

/// Where each header note moved to a side column goes (by index in `notes`): the
/// right-most button's note lowest, each one further left above it, so their arrows
/// do not cross. `iy` is the screenshot's top on the canvas.
pub(super) fn spilled_note_ys(notes: &[Placed], iy: f64, scale: f64) -> HashMap<usize, f64> {
    let mut spill_y = HashMap::new();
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
    spill_y
}

/// Many header buttons with notes do not fit in one row above the screenshot: the
/// later ones would slide far from their button and their arrows cut across the
/// screen. Those go to the nearest side column instead, level with the header.
pub(super) fn spill_crowded_top_notes(notes: &mut [Placed], scale: f64) {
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
pub(super) fn free_spot(
    element: Rect,
    (w, h): (f64, f64),
    image: Rect,
    obstacles: &[Rect],
    taken: &[Rect],
    arrows: &[Segment],
    corridors: &[Rect],
) -> Option<((f64, f64), Side)> {
    let Rect {
        x: ex,
        y: ey,
        w: ew,
        h: eh,
    } = element;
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
    let hits = |r: &Rect, (x, y): (f64, f64)| {
        let m = 6.0;
        x < r.x + r.w + m && x + w > r.x - m && y < r.y + r.h + m && y + h > r.y - m
    };
    candidates.into_iter().find(|&((x, y), side)| {
        // Where its arrow will end: the element's edge on the note's side.
        let tip = match side {
            Side::Right => (ex + ew, ey + eh / 2.0),
            Side::Left => (ex, ey + eh / 2.0),
            Side::Bottom => (ex + ew / 2.0, ey + eh),
            Side::Top => (ex + ew / 2.0, ey),
        };
        x >= image.x + 8.0
            && y >= image.y + 8.0
            && x + w <= image.x + image.w - 8.0
            && y + h <= image.y + image.h - 8.0
            && !obstacles.iter().any(|r| hits(r, (x, y)))
            && !taken.iter().any(|r| hits(r, (x, y)))
            // Not on an arrow already drawn, and its own arrow over no other note.
            && !arrows
                .iter()
                .any(|&(a, b)| crosses(a, b, Rect::new(x, y, w, h), CLEARANCE))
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

/// A new field's note, the team's short format: "[NEW] Approver (x_approver),
/// many2one to res.users", then one short line per rule in plain words
/// ("invisible when in Draft", "readonly once Approved").
pub(super) fn field_note(f: &NewField) -> String {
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
pub(super) fn short_type(field_type: &str) -> String {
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
pub(super) fn button_note(b: &NewButton) -> String {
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
