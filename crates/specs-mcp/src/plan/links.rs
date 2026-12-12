//! Links between screens, routed in lanes so they cross no note and no other link.

use std::collections::HashMap;

use anyhow::{bail, Result};
use excalidraw::{Color, Rect, Target};

use super::geometry::{crosses, crossing_arrows, text_width, CLEARANCE};
use super::layout::{at, Builder, SMALL};
use super::notes::Side;
use super::schema::{Link, ShotData};
use crate::anchors;

/// How far a link may run inside a screen to reach its element; farther, it stops
/// at the screen's border, level with the outlined element.
pub(super) const MAX_LINK_INSIDE: f64 = 150.0;

/// How far apart two arrows running side by side are.
pub(super) const LANE_GAP: f64 = 22.0;

impl Builder<'_> {
    /// A free x for a vertical run from y0 to y1: from `x`, stepping by `step`
    /// (outward from the screens), until no other link runs there and no text is
    /// crossed. `limit` keeps a run between two screens inside their gap.
    pub(super) fn free_lane(&self, x: f64, step: f64, y0: f64, y1: f64, limit: Option<f64>) -> f64 {
        let (y0, y1) = (y0.min(y1), y0.max(y1));
        let texts: Vec<Rect> = self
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
                    .any(|t| x > t.x - 6.0 && x < t.x + t.w + 6.0 && t.y < y1 && y0 < t.y + t.h)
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

    /// `p`, moved away from `other` (then towards it) until no other link starts or
    /// ends there. Moving away from the other end keeps its lane off a note's arrow
    /// ending at the same height.
    pub(super) fn free_port(&mut self, p: (f64, f64), other: Toward) -> (f64, f64) {
        let used = |q: (f64, f64)| {
            self.ports
                .iter()
                .any(|u| (u.0 - q.0).abs() < 12.0 && (u.1 - q.1).abs() < 8.0)
                || self
                    .rows
                    .iter()
                    .any(|u| (u.0 - q.0).abs() < 700.0 && q.1 > u.1 - 8.0 && q.1 < u.2 + 8.0)
        };
        let sign = match other {
            Toward::Above => -1.0,
            Toward::Below => 1.0,
        };
        let port = (0..=8)
            .chain((1..=8).map(|i| -i))
            .map(|i| (p.0, p.1 + sign * 10.0 * f64::from(i)))
            .find(|q| !used(*q))
            .unwrap_or(p);
        self.ports.push(port);
        port
    }

    /// The points of every arrow made so far, on the canvas.
    pub(super) fn arrow_paths(&self) -> Vec<Vec<(f64, f64)>> {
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

    pub(super) fn link(
        &mut self,
        index: usize,
        link: &Link,
        shots: &HashMap<String, ShotData>,
    ) -> Result<()> {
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
        let rect =
            |this: &Self, image: &str| this.scene.bounds(&[image.to_string()]).unwrap_or_default();
        let ends = Ends {
            from: rect(self, &from),
            to: rect(self, &to),
            start: self.link_end(
                link,
                &from,
                &link.from,
                link.from_anchor.as_deref(),
                color,
                shots,
            )?,
            end: self.link_end(link, &to, &link.to, link.to_anchor.as_deref(), color, shots)?,
        };
        let beside = ends.to.x >= ends.from.x + ends.from.w;
        let (p, q) = if beside {
            self.gap_ends(link, &ends)
        } else {
            ends.stacked()
        };
        // A screenshot between the two would be crossed: the link is not drawn.
        let others: Vec<Rect> = self
            .images
            .values()
            .filter(|id| **id != from && **id != to)
            .filter_map(|id| self.scene.bounds(std::slice::from_ref(id)))
            .collect();
        let in_the_way = |r: &Rect| {
            let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
            let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
            r.x < x1 && r.x + r.w > x0 && r.y < y1.max(y0 + 1.0) && r.y + r.h > y0
        };
        if others.iter().any(in_the_way) {
            // Screens far apart: an arrow round the page reads badly.
            self.warnings.push(format!(
                "The link {} -> {} is not drawn: other screens are between them. Put the two screens one after the other (or side by side with `horizontal`).",
                link.from, link.to
            ));
            return Ok(());
        }
        let route = if beside {
            self.gap_route(&ends, p, q)
        } else {
            self.margin_route(index, link, &ends)
        };
        let (arrow, _) = self.scene.add_flow_via(
            &Target::Point(route.start.0, route.start.1),
            &route.via,
            &Target::Point(route.end.0, route.end.1),
            color,
            None,
        )?;
        let label = link.label.as_deref().map(|text| {
            self.scene.add_text(
                text,
                at(route.label.0, route.label.1),
                Some(SMALL),
                Some(color),
            )
        });
        if whole {
            self.scene.style_line(&arrow, color, true)?;
        }
        self.made.push(arrow);
        self.made.extend(label);
        Ok(())
    }

    /// The element `anchor` names on a link's screen, outlined, in canvas units; `None`
    /// (the screen itself) without an anchor or when it is not there (a warning).
    fn link_end(
        &mut self,
        link: &Link,
        image: &str,
        screen: &str,
        anchor: Option<&str>,
        color: Color,
        shots: &HashMap<String, ShotData>,
    ) -> Result<Option<Rect>> {
        let Some(name) = anchor else { return Ok(None) };
        let Some(a) = shots
            .get(screen)
            .and_then(|s| anchors::locate(&s.map, &name.into()).ok())
        else {
            self.warnings.push(format!(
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
        let outline = self
            .scene
            .add_highlight(&corner, (a.w + 8.0, a.h + 8.0), Some(color))?;
        self.made.push(outline);
        let (x0, y0) = self.on_image(image, a.x, a.y)?;
        let (x1, y1) = self.on_image(image, a.x + a.w, a.y + a.h)?;
        Ok(Some(Rect::new(x0, y0, x1 - x0, y1 - y0)))
    }

    /// Side by side: from the element's right side (or the screen's right edge) to
    /// the target's left side (or the next screen's left edge), on free ports.
    fn gap_ends(&mut self, link: &Link, ends: &Ends) -> ((f64, f64), (f64, f64)) {
        let (f, t) = (ends.from, ends.to);
        let (sx, sy) = ends.start.map_or((f.x + f.w + 6.0, f.y + f.h / 2.0), |r| {
            if f.x + f.w - (r.x + r.w) > MAX_LINK_INSIDE {
                (f.x + f.w + 6.0, mid(r).1)
            } else {
                (r.x + r.w + 4.0, mid(r).1)
            }
        });
        let (ex, ey) = ends.end.map_or((t.x - 6.0, sy.clamp(t.y, t.y + t.h)), |r| {
            if r.x - t.x > MAX_LINK_INSIDE {
                (t.x - 6.0, mid(r).1)
            } else {
                (r.x - 4.0, mid(r).1)
            }
        });
        let ((sx, sy), (ex, ey)) = (
            self.free_port((sx, sy), Toward::of(sy, ey)),
            self.free_port((ex, ey), Toward::of(ey, sy)),
        );
        // Notes keep off where it leaves one screen and enters the next.
        self.learn_leg(&link.from, Side::Right, sy - f.y);
        self.learn_leg(&link.to, Side::Left, ey - t.y);
        ((sx, sy), (ex, ey))
    }

    fn learn_leg(&mut self, screen: &str, side: Side, y: f64) {
        self.learnt
            .legs
            .entry(screen.to_string())
            .or_default()
            .push((side, y));
    }

    /// Out of the first screen into the gap between the two, along it, then into
    /// the next: the label sits in the gap, never on a screenshot.
    fn gap_route(&mut self, ends: &Ends, p: (f64, f64), q: (f64, f64)) -> Route {
        let centre = (ends.from.x + ends.from.w + ends.to.x) / 2.0;
        let gx = self.free_lane(centre, LANE_GAP, p.1, q.1, Some(ends.to.x - 8.0));
        self.lanes.push((gx, p.1.min(q.1), p.1.max(q.1)));
        Route {
            start: p,
            end: q,
            via: vec![(gx, p.1), (gx, q.1)],
            label: (gx + 8.0, (p.1 + q.1) / 2.0),
        }
    }

    /// One below the other: out sideways to a margin, down it, and in sideways to
    /// the target, as in the team's specs; it never runs through the middle of a
    /// screenshot. The margin and lane are the ones crossing the fewest notes and
    /// arrows, decided in the first pass and kept in the next.
    fn margin_route(&mut self, index: usize, link: &Link, ends: &Ends) -> Route {
        let texts: Vec<Rect> = self
            .made
            .iter()
            .filter(|id| self.scene.is_text(id))
            .filter_map(|id| self.scene.bounds(std::slice::from_ref(id)))
            .collect();
        let near = if ends
            .start
            .is_none_or(|r| mid(r).0 < ends.from.x + ends.from.w / 2.0)
        {
            Margin::Left
        } else {
            Margin::Right
        };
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
        let (margin, lane) = match self.hints.sides.get(&index) {
            Some(&way) => way,
            None => [
                (near, Lane::Inner),
                (near.other(), Lane::Inner),
                (near, Lane::Outer),
                (near.other(), Lane::Outer),
            ]
            .into_iter()
            .min_by_key(|&(m, l)| hits(self.margin_path(ends, &texts, m, l)))
            .unwrap_or((near, Lane::Inner)),
        };
        self.learnt.sides.insert(index, (margin, lane));
        let (sp, ep, _) = self.margin_path(ends, &texts, margin, lane);
        let (sp, ep) = (
            self.free_port(sp, Toward::of(sp.1, ep.1)),
            self.free_port(ep, Toward::of(ep.1, sp.1)),
        );
        let side = match margin {
            Margin::Left => Side::Left,
            Margin::Right => Side::Right,
        };
        self.learn_leg(&link.from, side, sp.1 - ends.from.y);
        self.learn_leg(&link.to, side, ep.1 - ends.to.y);
        let mx = self.free_lane(
            lane_start(ends, &texts, margin, lane, sp.1, ep.1),
            margin.step(),
            sp.1,
            ep.1,
            None,
        );
        self.lanes.push((mx, sp.1.min(ep.1), sp.1.max(ep.1)));
        let text_w = link.label.as_deref().map_or(0.0, |t| text_width(t, SMALL));
        let lx = match margin {
            Margin::Left => mx - 10.0 - text_w,
            Margin::Right => mx + 10.0,
        };
        Route {
            start: sp,
            end: ep,
            via: vec![(mx, sp.1), (mx, ep.1)],
            label: (lx, (sp.1 + ep.1) / 2.0),
        }
    }

    /// Where a link down `margin` leaves and enters its screens, and the x of its
    /// lane. Out of an element to the screen's edge; from deep inside the screen,
    /// from the edge itself (the element is outlined), so the arrow does not run
    /// across the screen.
    fn margin_path(
        &self,
        ends: &Ends,
        texts: &[Rect],
        margin: Margin,
        lane: Lane,
    ) -> ((f64, f64), (f64, f64), f64) {
        let left = margin == Margin::Left;
        let out = |r: Rect, img: Rect| {
            let (edge, inner) = if left {
                (img.x, r.x)
            } else {
                (img.x + img.w, r.x + r.w)
            };
            let x = if (inner - edge).abs() > MAX_LINK_INSIDE {
                edge
            } else {
                inner
            };
            (if left { x - 4.0 } else { x + 4.0 }, mid(r).1)
        };
        let (f, t) = (ends.from, ends.to);
        let sp = ends
            .start
            .map_or((if left { f.x } else { f.x + f.w }, f.y + f.h * 0.9), |r| {
                out(r, f)
            });
        let ep = ends
            .end
            .map_or((if left { t.x } else { t.x + t.w }, t.y + 20.0), |r| {
                out(r, t)
            });
        let mx = self.free_lane(
            lane_start(ends, texts, margin, lane, sp.1, ep.1),
            margin.step(),
            sp.1,
            ep.1,
            None,
        );
        (sp, ep, mx)
    }
}

/// The two screens of a link (canvas units) and the elements it joins on them.
struct Ends {
    from: Rect,
    to: Rect,
    start: Option<Rect>,
    end: Option<Rect>,
}

impl Ends {
    /// One below the other: from the element's bottom to the target's top.
    fn stacked(&self) -> ((f64, f64), (f64, f64)) {
        let (f, t) = (self.from, self.to);
        let (sx, sy) = self.start.map_or((f.x + f.w / 2.0, f.y + f.h + 6.0), |r| {
            (mid(r).0, r.y + r.h + 4.0)
        });
        let (ex, ey) = self.end.map_or((sx.clamp(t.x, t.x + t.w), t.y - 6.0), |r| {
            (mid(r).0, r.y - 4.0)
        });
        ((sx, sy), (ex, ey))
    }
}

/// A link's path: its ends, the corners between and where its label goes.
struct Route {
    start: (f64, f64),
    end: (f64, f64),
    via: Vec<(f64, f64)>,
    label: (f64, f64),
}

/// The side of the screens a link between stacked screens runs down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Margin {
    Left,
    Right,
}

impl Margin {
    fn other(self) -> Margin {
        match self {
            Margin::Left => Margin::Right,
            Margin::Right => Margin::Left,
        }
    }

    /// From one lane to the next, outward from the screens.
    fn step(self) -> f64 {
        match self {
            Margin::Left => -LANE_GAP,
            Margin::Right => LANE_GAP,
        }
    }
}

/// Where in its margin a link runs: next to the screens, or beyond the notes beside
/// them, so it crosses none of their arrows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lane {
    Inner,
    Outer,
}

/// Where the other end of a link is, seen from one end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Toward {
    Above,
    Below,
}

impl Toward {
    /// From an end at `y`, the other end at `other_y`.
    fn of(y: f64, other_y: f64) -> Toward {
        if other_y < y {
            Toward::Above
        } else {
            Toward::Below
        }
    }
}

fn mid(r: Rect) -> (f64, f64) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// The x where a lane down `margin` from y0 to y1 starts looking for room.
fn lane_start(ends: &Ends, texts: &[Rect], margin: Margin, lane: Lane, y0: f64, y1: f64) -> f64 {
    let (f, t) = (ends.from, ends.to);
    let (y0, y1) = (y0.min(y1), y0.max(y1));
    let beside = texts.iter().filter(|r| r.y < y1 && r.y + r.h > y0);
    match margin {
        Margin::Left => {
            let edge = f.x.min(t.x);
            let notes = beside
                .filter(|r| r.x + r.w <= edge)
                .map(|r| r.x)
                .fold(edge, f64::min);
            match lane {
                Lane::Outer => notes - 25.0,
                Lane::Inner => edge - 25.0,
            }
        }
        Margin::Right => {
            let edge = (f.x + f.w).max(t.x + t.w);
            let notes = beside
                .filter(|r| r.x >= edge)
                .map(|r| r.x + r.w)
                .fold(edge, f64::max);
            match lane {
                Lane::Outer => notes + 25.0,
                Lane::Inner => edge + 25.0,
            }
        }
    }
}
