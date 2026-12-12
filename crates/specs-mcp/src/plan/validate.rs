//! Plan mistakes refused before any screenshot, and wording that reads like code.

use anyhow::{ensure, Result};

use super::schema::{FieldPlace, NoteSide, SpecPlan};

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
pub(super) const MAX_NOTE_LINES: usize = 5;

pub(super) const MAX_TEXT_LINES: usize = 2;

/// Business words, not code: the reader is a business analyst and a developer who
/// knows Odoo, so "cancel this quotation", not "action_cancel()".
pub(super) fn plain(lines: &[String]) -> Result<()> {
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

/// Whether " > " compares two things rather than walk a menu path such as
/// "Employees > Departments" (a capitalised word on both sides).
pub(super) fn compares(line: &str) -> bool {
    let parts: Vec<&str> = line.split(" > ").collect();
    parts.windows(2).any(|w| {
        let before = w[0].split_whitespace().last().unwrap_or("");
        let after = w[1].split_whitespace().next().unwrap_or("");
        let menu = |word: &str| word.chars().next().is_some_and(char::is_uppercase);
        !(menu(before) && menu(after))
    })
}
