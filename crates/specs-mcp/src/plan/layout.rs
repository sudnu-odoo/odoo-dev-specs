//! The layout pass: title, sections and screens with their notes, top to bottom.

use std::collections::HashMap;

use anyhow::Result;
use excalidraw::{Color, Placement, Rect, Scene, Target};

use crate::anchors::{self, Anchor};
use crate::browser::{Element, Kind, ShotProblem};

use super::links::{Lane, Margin};
use super::notes::{
    button_note, dialog_around, field_note, free_spot, spill_crowded_top_notes, spilled_note_ys,
    NoteRequest, Placed, Side,
};
use super::prepare::proto_name;
use super::schema::{FieldPlace, NewField, Screen, Section, ShotData, SpecPlan};
use super::screens;

pub(super) const TITLE: f64 = 36.0;

pub(super) const HEADING: f64 = 28.0;

pub(super) const BODY: f64 = 20.0;

pub(super) const SMALL: f64 = 16.0;

pub(super) const LINE: f64 = BODY * 1.25;

pub(super) const SCREEN_WIDTH: f64 = 1400.0;

pub(super) const SIDE_SCREEN_WIDTH: f64 = 1000.0;

/// From a screenshot's right edge to its notes, and the notes' width.
pub(super) const NOTES_GAP: f64 = 60.0;

pub(super) const SECTION_GAP: f64 = 100.0;

pub(super) const PANEL_PADDING: f64 = 30.0;

pub(super) const BLOCK_GAP: f64 = 60.0;

/// Colours carry no meaning: each element (its outline, arrow and note) takes the
/// next one, so neighbours differ. Orange is kept for conditions and cases.
pub(super) const PALETTE: [Color; 4] = [Color::Red, Color::Blue, Color::Green, Color::Purple];

/// Replace what an earlier plan built with the layout of this one. Elements the user
/// or the assistant added by hand are kept (below the new spec when they were there).
/// Lay the spec out on the scene: title, context, sections, links. Returns the
/// builder (to finish and check) and the y under the last section.
pub(super) fn draw<'a>(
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

/// What a first layout pass learns, for the real one: how far right each stacked
/// screen goes (the widest left column of its section), where each link enters
/// or leaves a screen (notes keep clear of those spots), and the side each link
/// took.
#[derive(Default, Clone)]
pub(super) struct Hints {
    /// Screen name -> width kept for notes on its left.
    pub(super) left: HashMap<String, f64>,
    /// Screen name -> (side, y on the screenshot in canvas units from its top).
    pub(super) legs: HashMap<String, Vec<(Side, f64)>>,
    /// Link index -> the margin and lane it runs down.
    pub(super) sides: HashMap<usize, (Margin, Lane)>,
}

pub(super) struct Builder<'a> {
    pub(super) scene: &'a mut Scene,
    pub(super) made: Vec<String>,
    /// Screen name -> its image element.
    pub(super) images: HashMap<String, String>,
    pub(super) warnings: Vec<String>,
    /// How many elements took a colour so far.
    pub(super) painted: usize,
    /// New things that are not on their screenshot: the build stops on them.
    pub(super) missing: Vec<String>,
    /// Notes put on purpose inside a screenshot's empty space.
    pub(super) placed_inside: Vec<String>,
    /// New models: prototype name -> how the spec names it.
    pub(super) new_models: HashMap<String, String>,
    /// Vertical runs taken by link arrows, (x, y_top, y_bottom): the next link
    /// takes its own lane so arrows never run on top of each other.
    pub(super) lanes: Vec<(f64, f64, f64)>,
    /// Points where link arrows start or end, so two links on one element leave it
    /// apart.
    pub(super) ports: Vec<(f64, f64)>,
    /// Where notes' arrows end: a link entering the same screen keeps off their
    /// height, so it does not run into them.
    pub(super) rows: Vec<(f64, f64, f64)>,
    /// From the first pass (empty during it).
    pub(super) hints: Hints,
    /// What this pass learns, for the next.
    pub(super) learnt: Hints,
}

impl Builder<'_> {
    /// The colour of the next element.
    pub(super) fn next_color(&mut self) -> Color {
        self.painted += 1;
        PALETTE[(self.painted - 1) % PALETTE.len()]
    }

    /// Write text at (x, y); returns the y below it.
    pub(super) fn text(
        &mut self,
        content: &str,
        x: f64,
        y: f64,
        size: f64,
        color: Option<Color>,
    ) -> f64 {
        let id = self.scene.add_text(content, at(x, y), Some(size), color);
        self.made.push(id.clone());
        self.bottom(&id)
    }

    pub(super) fn bottom(&self, id: &str) -> f64 {
        self.scene
            .bounds(&[id.to_string()])
            .map(|r| r.y + r.h)
            .unwrap_or_default()
    }

    pub(super) fn section(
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
        let Rect {
            x: bx,
            y: by,
            w: bw,
            h: bh,
        } = self
            .scene
            .bounds(&ids)
            .unwrap_or(Rect::new(0.0, top, 0.0, 0.0));
        // A frame only tells requirements apart: one requirement needs none.
        if !framed {
            return Ok(by + bh);
        }
        let panel = self.scene.add_outline(Rect::new(
            bx - PANEL_PADDING,
            by - PANEL_PADDING,
            bw + 2.0 * PANEL_PADDING,
            bh + 2.0 * PANEL_PADDING,
        ));
        self.made.push(panel);
        Ok(by + bh + PANEL_PADDING)
    }

    pub(super) fn screen(
        &mut self,
        screen: &Screen,
        shot: &ShotData,
        x: f64,
        y: f64,
        width: f64,
    ) -> Result<(f64, f64)> {
        let first = self.made.len();
        let (pw, ph) = excalidraw::png_size(&shot.png)?;
        let (pw, ph) = (f64::from(pw), f64::from(ph));
        let scale = width / pw;
        let mut notes = self.screen_notes(screen, shot, (pw, ph));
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
        let y = self.screen_heading(screen, ix, y);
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
        let rect = self
            .scene
            .bounds(std::slice::from_ref(&image))
            .expect("just added");
        let Rect {
            y: iy,
            w: iw,
            h: ih,
            ..
        } = rect;
        let shown = Shown {
            image,
            rect,
            map: &shot.map,
        };
        // Where each note goes: rows above and below, columns left and right, each
        // in the order of what it points at so arrows do not cross.
        notes.sort_by(|a, b| a.order().total_cmp(&b.order()));
        let mut next_x = [x, x]; // [top row, bottom row]
        let mut free = [iy, iy]; // [right column, left column]
        let spill_y = spilled_note_ys(&notes, iy, scale);
        let mut bends = [0usize; 2];
        let legs = self
            .hints
            .legs
            .get(&screen.name)
            .cloned()
            .unwrap_or_default();
        if let Some(below) = self.failed_popup(screen, shot, (ix + iw + NOTES_GAP, iy)) {
            free[0] = below;
        }
        let mut bottom = iy + ih;
        let bottom_y = iy + ih + NOTES_GAP;
        // What is on the screenshot, in canvas units: a note put inside it must not
        // cover any of it, nor another note.
        let on_canvas =
            |a: Rect| Rect::new(ix + a.x * scale, iy + a.y * scale, a.w * scale, a.h * scale);
        let obstacles: Vec<Rect> = shot
            .map
            .iter()
            .filter(|e| e.w > 0.0)
            .map(|e| on_canvas(e.rect()))
            .collect();
        let mut taken: Vec<Rect> = Vec::new();
        let mut inside_arrows: Vec<((f64, f64), (f64, f64))> = Vec::new();
        // Where the arrows of side notes will run (from their element out to the
        // screenshot's edge): a note put inside the screenshot keeps out of them.
        let corridors: Vec<Option<Rect>> = notes
            .iter()
            .map(|n| {
                let e = on_canvas(n.area?);
                match n.side {
                    Side::Right => Some(Rect::new(e.x + e.w, e.y, ix + iw - (e.x + e.w), e.h)),
                    Side::Left => Some(Rect::new(ix, e.y, e.x - ix, e.h)),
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
            let others: Vec<Rect> = corridors
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .filter_map(|(_, c)| *c)
                .collect();
            let inside = n.area.filter(|_| crowded).and_then(|a| {
                free_spot(
                    on_canvas(a),
                    (n.width, n.height),
                    Rect::new(ix, iy, iw, ih),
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
                taken.push(Rect::new(x, y, n.width, n.height));
                if let Some(a) = n.area {
                    let e = on_canvas(a);
                    let tip = match side {
                        Side::Right => (e.x + e.w, e.y + e.h / 2.0),
                        Side::Left => (e.x, e.y + e.h / 2.0),
                        Side::Bottom => (e.x + e.w / 2.0, e.y + e.h),
                        Side::Top => (e.x + e.w / 2.0, e.y),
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
            self.note_pointer(n, &id, side, (nx, ny), inside.is_some(), &shown, &mut bends)?;
        }
        let right = self
            .scene
            .bounds(&self.made[first..])
            .map_or(0.0, |r| r.x + r.w);
        Ok((right, bottom))
    }

    /// What each note of a screen says and points at, in screenshot pixels: its new
    /// fields, its new buttons, then its own notes.
    fn screen_notes(&mut self, screen: &Screen, shot: &ShotData, size: (f64, f64)) -> Vec<Placed> {
        let mut notes: Vec<Placed> = Vec::new();
        for f in &screen.new_fields {
            let (text, area) = self.field_spot(screen, shot, f);
            let color = self.next_color();
            let request = NoteRequest {
                text,
                area,
                outline: true,
                color,
                asked: None,
            };
            notes.push(Placed::new(request, size));
        }
        for nb in &screen.new_buttons {
            let area = anchors::locate(&shot.map, &Anchor::Of(Kind::Button, nb.label.clone())).ok();
            if area.is_none() {
                self.missing.push(format!(
                    "{}: the new button \"{}\" is not on the screenshot (check its `after` button and the screen's `model`).",
                    screen.name, nb.label
                ));
            }
            let text = button_note(nb);
            let color = self.next_color();
            let request = NoteRequest {
                text,
                area,
                outline: true,
                color,
                asked: None,
            };
            notes.push(Placed::new(request, size));
        }
        for n in &screen.notes {
            let area = match &n.anchor {
                Some(anchor) => match anchors::locate(&shot.map, &anchor.as_str().into()) {
                    Ok(a) => Some(a),
                    Err(e) => {
                        self.warnings.push(format!("{}: {e:#}", screen.name));
                        None
                    }
                },
                None => None,
            };
            let color = self.next_color();
            let request = NoteRequest {
                text: n.lines.join("\n"),
                area,
                outline: n.outline.unwrap_or(true),
                color,
                asked: n.side,
            };
            notes.push(Placed::new(request, size));
        }
        notes
    }

    /// The case, caption and model above a screenshot; returns the y below them.
    fn screen_heading(&mut self, screen: &Screen, ix: f64, mut y: f64) -> f64 {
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
        y
    }

    /// A pop-up Odoo could not open, drawn at `(px, py)` beside the screenshot
    /// instead (the top of the right column); returns the y below it.
    fn failed_popup(
        &mut self,
        screen: &Screen,
        shot: &ShotData,
        (px, py): (f64, f64),
    ) -> Option<f64> {
        let failed = shot
            .problems
            .iter()
            .any(|p| matches!(p, ShotProblem::PopupFailed { .. }));
        let popup = screen
            .scenario
            .as_ref()
            .and_then(|sc| sc.popup.as_ref())
            .filter(|_| failed)?;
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
            let id = self
                .scene
                .add_text(&content, at(px + 20.0, py + 20.0), Some(BODY), None);
            self.made.push(id.clone());
            let Rect { w, h, .. } = self
                .scene
                .bounds(std::slice::from_ref(&id))
                .unwrap_or_default();
            let frame = self
                .scene
                .add_outline(Rect::new(px, py, w + 40.0, h + 40.0));
            self.made.push(frame);
            Some(py + h + 40.0 + 24.0)
        }
    }

    /// The arrow from note `id`, placed at `(nx, ny)` on `side`, to what it points
    /// at, and its outline. `bends` counts the arrows already bent in each side
    /// column ([right, left]).
    #[expect(
        clippy::too_many_arguments,
        reason = "one note's placement, decided by the caller"
    )]
    fn note_pointer(
        &mut self,
        n: &Placed,
        id: &str,
        side: Side,
        (nx, ny): (f64, f64),
        inside: bool,
        shown: &Shown,
        bends: &mut [usize; 2],
    ) -> Result<()> {
        let Some(a) = n.area else { return Ok(()) };
        let image = &shown.image;
        let Rect { x: ix, w: iw, .. } = shown.rect;
        // Something on a pop-up: the arrow stops at the pop-up's border, level
        // with it, instead of crossing the pop-up (it is outlined anyway).
        let edge = dialog_around(shown.map, a).unwrap_or(a);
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
        let (_, tip_y) = self.on_image(image, tx, ty)?;
        let first_line = ny + LINE / 2.0;
        let pushed = !inside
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
            .push(self.scene.add_pointer_via(id, &via, &tip, Some(n.color))?);
        // Links ending on the same element keep off this arrow's height.
        let (tip_x, _) = self.on_image(image, tx, ty)?;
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
        Ok(())
    }

    /// Where a new field is on the screenshot (its real place once prototyped, else
    /// the field it goes next to) and its note.
    pub(super) fn field_spot(
        &mut self,
        screen: &Screen,
        shot: &ShotData,
        field: &NewField,
    ) -> (String, Option<Rect>) {
        let names = [field.technical.clone(), proto_name(&field.technical)];
        let found = names
            .iter()
            .map(|n| Anchor::Row(n.clone()))
            .chain(names.iter().map(|n| Anchor::Of(Kind::Column, n.clone())))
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
        let near = |kind| Anchor::Of(kind, field.near.clone());
        match anchors::locate(&shot.map, &near(Kind::Field))
            .or_else(|_| anchors::locate(&shot.map, &near(Kind::Label)))
            .or_else(|_| anchors::locate(&shot.map, &field.near.as_str().into()))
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

    pub(super) fn on_image(&self, image: &str, x: f64, y: f64) -> Result<(f64, f64)> {
        self.scene.resolve(&Target::OnImage {
            image: image.to_string(),
            x,
            y,
        })
    }
}

pub(super) fn at(x: f64, y: f64) -> Placement {
    Placement {
        x: Some(x),
        y: Some(y),
    }
}

/// A screenshot as placed: its image element, where it is on the canvas, and its map.
struct Shown<'m> {
    image: String,
    rect: Rect,
    map: &'m [Element],
}
