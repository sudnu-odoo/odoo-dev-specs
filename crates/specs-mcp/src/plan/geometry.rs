//! Lines, boxes and arrows on the canvas.

use excalidraw::Rect;

/// A straight line on the canvas, from one point to another.
pub(super) type Segment = ((f64, f64), (f64, f64));

/// Whether the straight line a-b passes through the box grown by `margin`.
pub(super) fn crosses(a: (f64, f64), b: (f64, f64), r: Rect, margin: f64) -> bool {
    (1..50).any(|i| {
        let t = f64::from(i) / 50.0;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        r.has_point((x, y), margin)
    })
}

/// Room kept around a text or note an arrow must not touch.
pub(super) const CLEARANCE: f64 = 4.0;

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

pub(super) fn text_width(text: &str, size: f64) -> f64 {
    text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * size * 0.62
}
