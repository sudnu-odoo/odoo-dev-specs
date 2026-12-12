//! What a reader would trip over in the finished layout, as warnings.

use excalidraw::Rect;

use super::geometry::{crosses, crossing_arrows, overlapping_arrows};
use super::layout::Builder;

impl Builder<'_> {
    /// What a reader would trip over, as warnings to fix: a note covering a
    /// screenshot, an arrow crossing a screenshot it does not point into.
    pub(super) fn check_layout(&mut self) {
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
        let screens: Vec<(String, Rect)> = self
            .images
            .iter()
            .filter_map(|(name, id)| {
                Some((name.clone(), self.scene.bounds(std::slice::from_ref(id))?))
            })
            .collect();
        let inside = |(x, y): (f64, f64), r: &Rect| {
            x > r.x + 2.0 && x < r.x + r.w - 2.0 && y > r.y + 2.0 && y < r.y + r.h - 2.0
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
                        if x < r.x + r.w && x + w > r.x && y < r.y + r.h && y + h > r.y {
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
                    Rect::new(num(e, "x"), num(e, "y"), num(e, "width"), num(e, "height")),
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
                let inner = Rect::new(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0);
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
                if p.x < q.x + q.w && q.x < p.x + p.w && p.y < q.y + q.h && q.y < p.y + p.h {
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
}
