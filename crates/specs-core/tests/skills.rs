//! People's own skills next to the built-in ones: written, imported, shared,
//! given to sessions and asked for with `/id`.

use std::fs;

use specs_core::skills::{self, SkillDraft};
use specs_core::workspace::Workspace;

fn workspace() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::new(dir.path());
    (dir, ws)
}

fn draft(name: &str) -> SkillDraft {
    SkillDraft {
        name: name.into(),
        description: "Check stock valuation before a change.".into(),
        body: "1. Read the valuation layers.\n2. Compare totals.".into(),
    }
}

#[test]
fn built_in_skills_are_listed_readable_and_cannot_be_changed() {
    let (_d, ws) = workspace();
    let all = skills::list(&ws);
    assert!(all.iter().any(|s| s.id == "impact-check" && s.built_in));
    let skill = skills::read(&ws, "impact-check").unwrap();
    assert!(skill.body.starts_with("# Impact check"));
    assert!(skills::save(&ws, Some("impact-check"), &draft("Impact check")).is_err());
    assert!(skills::delete(&ws, "impact-check").is_err());
    // Its name is taken: a new skill cannot shadow it.
    assert!(skills::save(&ws, None, &draft("Impact check")).is_err());
}

#[test]
fn own_skills_are_written_renamed_and_deleted() {
    let (_d, ws) = workspace();
    let made = skills::save(&ws, None, &draft("Valuation check")).unwrap();
    assert_eq!(made.id, "valuation-check");
    assert!(!made.built_in);
    let read = skills::read(&ws, "valuation-check").unwrap();
    assert_eq!(
        read.body,
        "1. Read the valuation layers.\n2. Compare totals.\n"
    );
    assert!(
        skills::save(&ws, None, &draft("Valuation check")).is_err(),
        "names are unique"
    );
    assert!(skills::save(
        &ws,
        None,
        &SkillDraft {
            description: " ".into(),
            ..draft("X")
        }
    )
    .is_err());

    let renamed = skills::save(&ws, Some("valuation-check"), &draft("Stock valuation")).unwrap();
    assert_eq!(renamed.id, "stock-valuation");
    assert!(skills::read(&ws, "valuation-check").is_err());
    skills::delete(&ws, "stock-valuation").unwrap();
    assert!(skills::list(&ws).iter().all(|s| s.built_in));
    assert!(skills::read(&ws, "../../etc/passwd").is_err());
}

#[test]
fn a_built_in_skill_is_duplicated_into_an_editable_one() {
    let (_d, ws) = workspace();
    let copy = skills::duplicate(&ws, "impact-check").unwrap();
    assert_eq!(
        (copy.id.as_str(), copy.built_in),
        ("impact-check-copy", false)
    );
    let again = skills::duplicate(&ws, "impact-check").unwrap();
    assert_eq!(again.id, "impact-check-copy-2");
    let mut changed = draft("Impact check copy");
    changed.body = "Mine".into();
    skills::save(&ws, Some("impact-check-copy"), &changed).unwrap();
    assert_eq!(
        skills::read(&ws, "impact-check-copy").unwrap().body,
        "Mine\n"
    );
}

#[test]
fn a_skill_shared_as_a_file_or_a_claude_skill_folder_is_imported_and_exported() {
    let (d, ws) = workspace();
    let shared = d.path().join("pricing.md");
    fs::write(&shared, "---\nname: Pricing rules\ndescription: Price lists per customer.\n---\n\nUse pricelists.\n").unwrap();
    let a = skills::import(&ws, &shared).unwrap();
    assert_eq!(
        (a.id.as_str(), a.description.as_str()),
        ("pricing-rules", "Price lists per customer.")
    );
    // The same file twice: kept twice, under a new name.
    assert_eq!(skills::import(&ws, &shared).unwrap().id, "pricing-rules-2");

    let folder = d.path().join("landed-costs");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("SKILL.md"), "Split freight by value.").unwrap();
    let b = skills::import(&ws, &folder).unwrap();
    assert_eq!(b.id, "landed-costs");

    let empty = d.path().join("empty.md");
    fs::write(&empty, "---\nname: Nothing\n---\n").unwrap();
    assert!(skills::import(&ws, &empty).is_err());

    let out = d.path().join("out.md");
    skills::export(&ws, "pricing-rules", &out).unwrap();
    let back = skills::import(&ws, &out).unwrap();
    assert_eq!(
        skills::read(&ws, &back.id).unwrap().body,
        "Use pricelists.\n"
    );
}

#[test]
fn sessions_get_people_s_skills_and_messages_ask_for_skills_by_token() {
    let (d, ws) = workspace();
    let session = d.path().join("session");
    fs::create_dir(&session).unwrap();
    skills::save(&ws, None, &draft("Valuation check")).unwrap();
    skills::install(&ws, &session).unwrap();
    let index = fs::read_to_string(session.join("skills/INDEX.md")).unwrap();
    assert!(index.contains("`skills/valuation-check.md`: Check stock valuation"));
    assert!(session.join("skills/valuation-check.md").is_file());

    let line = skills::requested(
        &ws,
        "Please /impact-check and /valuation-check, then /impact-check.",
    )
    .unwrap();
    assert_eq!(
        line,
        "[Skills asked for: read `guides/impact-check.md`, `skills/valuation-check.md` with your Read tool first and follow them for this message.]"
    );
    assert_eq!(
        skills::requested(&ws, "Compare /version-sh-19.0 and a/b"),
        None
    );

    // A deleted skill leaves the session too.
    skills::delete(&ws, "valuation-check").unwrap();
    skills::install(&ws, &session).unwrap();
    assert!(!session.join("skills").exists());
}
