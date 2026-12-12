//! Links between screens, routed in lanes so they cross no note and no other link.

use std::collections::HashMap;

use anyhow::{bail, Result};
use excalidraw::{Rect, Target};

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

    /// `p`, moved down (then up) until no other link starts or ends there.
    /// `up`: the link comes from (or goes) above, so moving up keeps its lane off
    /// a note's arrow ending at the same height.
    pub(super) fn free_port(&mut self, p: (f64, f64), up: bool) -> (f64, f64) {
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
        // From an element of one screen (the button clicked, a field copied) to the
        // next screen or to an element of it (the status, the field filled): both are
        // outlined and the arrow runs from one to the other, as in a mapping.
        let rect =
            |this: &Self, image: &str| this.scene.bounds(&[image.to_string()]).unwrap_or_default();
        let from_img = rect(self, &from);
        let to_img = rect(self, &to);
        let Rect {
            x: fx,
            y: fy,
            w: fw,
            h: fh,
        } = from_img;
        let Rect {
            x: tx,
            y: ty,
            w: tw,
            h: th,
        } = to_img;
        let spot = |this: &mut Self,
                    image: &str,
                    screen: &str,
                    anchor: Option<&str>|
         -> Result<Option<Rect>> {
            let Some(name) = anchor else { return Ok(None) };
            let Some(a) = shots
                .get(screen)
                .and_then(|s| anchors::locate(&s.map, &name.into()).ok())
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
            Ok(Some(Rect::new(x0, y0, x1 - x0, y1 - y0)))
        };
        let start_at = spot(self, &from, &link.from, link.from_anchor.as_deref())?;
        let end_at = spot(self, &to, &link.to, link.to_anchor.as_deref())?;
        let beside = tx >= fx + fw;
        let mid = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (start, end) = if beside {
            // Side by side: from the element's right side (or the screen's right edge)
            // to the target's left side (or the next screen's left edge).
            let (sx, sy) = start_at.map_or((fx + fw + 6.0, fy + fh / 2.0), |r| {
                if fx + fw - (r.x + r.w) > MAX_LINK_INSIDE {
                    (fx + fw + 6.0, mid(r).1)
                } else {
                    (r.x + r.w + 4.0, mid(r).1)
                }
            });
            let (ex, ey) = end_at.map_or((tx - 6.0, sy.clamp(ty, ty + th)), |r| {
                if r.x - tx > MAX_LINK_INSIDE {
                    (tx - 6.0, mid(r).1)
                } else {
                    (r.x - 4.0, mid(r).1)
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
                (mid(r).0, r.y + r.h + 4.0)
            });
            let (ex, ey) =
                end_at.map_or((sx.clamp(tx, tx + tw), ty - 6.0), |r| (mid(r).0, r.y - 4.0));
            (Target::Point(sx, sy), Target::Point(ex, ey))
        };
        // A screenshot between the two would be crossed: go around, below them all.
        let resolve = |t: &Target| match t {
            Target::Point(x, y) => (*x, *y),
            Target::OnImage { .. } => (0.0, 0.0),
        };
        let (p, q) = (resolve(&start), resolve(&end));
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
                let texts: Vec<Rect> = self
                    .made
                    .iter()
                    .filter(|id| self.scene.is_text(id))
                    .filter_map(|id| self.scene.bounds(std::slice::from_ref(id)))
                    .collect();
                // Where a lane starts: next to the screens (inner), or beyond the
                // notes beside them (outer), so it crosses none of their arrows.
                let lane_from = |left: bool, outer: bool, y0: f64, y1: f64| {
                    let (y0, y1) = (y0.min(y1), y0.max(y1));
                    let beside = texts.iter().filter(|t| t.y < y1 && t.y + t.h > y0);
                    if left {
                        let edge = fx.min(tx);
                        let notes = beside
                            .filter(|t| t.x + t.w <= edge)
                            .map(|t| t.x)
                            .fold(edge, f64::min);
                        if outer {
                            notes - 25.0
                        } else {
                            edge - 25.0
                        }
                    } else {
                        let edge = (fx + fw).max(tx + tw);
                        let notes = beside
                            .filter(|t| t.x >= edge)
                            .map(|t| t.x + t.w)
                            .fold(edge, f64::max);
                        if outer {
                            notes + 25.0
                        } else {
                            edge + 25.0
                        }
                    }
                };
                let route = |this: &Self, left: bool, outer: bool| {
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
}
