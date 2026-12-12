//! A whole spec described as content (sections, screens, notes, new fields, tests)
//! and laid out by code: the assistant decides what to say, never where it goes.
//! One plan replaces dozens of drawing calls, and nothing can overlap by accident.

mod check;
mod geometry;
mod layout;
mod links;
mod notes;
mod prepare;
mod schema;
mod validate;

use std::collections::HashMap;

use anyhow::{ensure, Result};
use excalidraw::Scene;

pub use geometry::{crossing_arrows, overlapping_arrows};
pub use prepare::{auto_prototype, heal, needs_chatter, wanted_fields};
pub use schema::{
    FieldPlace, Link, NewButton, NewField, Note, NoteSide, Report, Screen, Section, ShotData,
    SpecPlan,
};
pub use validate::validate;

use layout::{draw, Hints, BODY, HEADING, SECTION_GAP};
use validate::plain;

/// Elements made by the builder carry this tag, so a new plan replaces them.
pub const TAG: &str = "spec_build";

/// Every screen of the plan, in order.
pub fn screens(plan: &SpecPlan) -> Vec<&Screen> {
    plan.sections.iter().flat_map(|s| &s.screens).collect()
}

/// Replace what an earlier plan built with the layout of this one. Elements the user
/// or the assistant added by hand are kept (below the new spec when they were there).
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
