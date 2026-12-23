//! Skills: instructions the AI follows for one kind of work. The app ships
//! built-in skills (the consultant guides, read-only); people add their own,
//! shared by every project. A skill is one Markdown file with a name and a
//! description in its front matter, the format Claude Code skills use, so a
//! skill can be shared as a file. `/skill-id` in a message makes the AI follow it.

use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};

use crate::fsutil::write_atomic;
use crate::workspace::Workspace;

/// Where people's own skills are kept, under the workspace root.
const STORE: &str = ".skills";
/// The folder, inside a session, that receives people's own skills.
pub const SESSION_DIR: &str = "skills";
/// The list of people's skills the AI reads, inside [`SESSION_DIR`].
pub const INDEX: &str = "INDEX.md";

/// The built-in skills: the guides shipped with the app, as (id, name, description).
const BUILT_IN: &[(&str, &str, &str)] = &[
    (
        "analysis",
        "Analysis",
        "Analyse any request, grounded in the Odoo source.",
    ),
    (
        "impact-check",
        "Impact check",
        "Before changing existing behaviour (stock, valuation, accounting, dates, flows): find what else it touches and design it safely.",
    ),
    (
        "odoo-online",
        "Odoo Online",
        "What Odoo Online allows and what not.",
    ),
    ("odoo-sh", "Odoo.sh", "What Odoo.sh allows, and what is risky."),
    (
        "moving-to-sh",
        "Moving to Odoo.sh",
        "A client moving from Odoo Online to Odoo.sh.",
    ),
    (
        "upgrade-impact",
        "Upgrade impact",
        "A client upgrading to a newer Odoo version.",
    ),
    (
        "spec-patterns",
        "Spec patterns",
        "A setting, access rights, a printed document (PDF), a report, or attached reports.",
    ),
    (
        "lessons",
        "Lessons",
        "Lessons from earlier specs, read before designing one.",
    ),
];

/// A skill as listed: what it is for, without its instructions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkillInfo {
    /// Its `/` token in a message, e.g. "impact-check".
    pub id: String,
    pub name: String,
    /// When to use it; the AI decides from this.
    pub description: String,
    /// Shipped with the app: it can be read and duplicated, not changed.
    pub built_in: bool,
    /// Unix time in milliseconds; 0 for built-in skills.
    #[ts(type = "number")]
    pub updated_at: u64,
}

/// A skill with its instructions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Skill {
    pub info: SkillInfo,
    /// The instructions, in Markdown.
    pub body: String,
}

/// A skill as written in the form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkillDraft {
    pub name: String,
    pub description: String,
    pub body: String,
}

fn store(ws: &Workspace) -> PathBuf {
    ws.root().join(STORE)
}

fn built_in_text(id: &str) -> Option<&'static str> {
    crate::guides::GUIDES
        .iter()
        .find(|(file, _)| file.strip_suffix(".md") == Some(id))
        .map(|(_, text)| *text)
}

/// "Stock valuation check" → "stock-valuation-check".
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// The front matter and body of a skill file. Files without front matter are
/// all body.
fn parse(text: &str) -> (Option<String>, Option<String>, String) {
    let text = text.trim_start_matches('\u{feff}');
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (None, None, text.to_string());
    };
    let Some(end) = rest.find("\n---") else {
        return (None, None, text.to_string());
    };
    let (head, body) = (&rest[..end], &rest[end + 4..]);
    let body = body.trim_start_matches(['\r', '\n']).to_string();
    let field = |key: &str| {
        head.lines().find_map(|l| {
            l.strip_prefix(key)
                .and_then(|v| v.strip_prefix(':'))
                .map(|v| v.trim().trim_matches('"').to_string())
                .filter(|v| !v.is_empty())
        })
    };
    (field("name"), field("description"), body)
}

fn render(draft: &SkillDraft) -> String {
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    format!(
        "---\nname: {}\ndescription: {}\n---\n\n{}\n",
        one_line(&draft.name),
        one_line(&draft.description),
        draft.body.trim()
    )
}

fn modified_ms(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

fn read_own(path: &Path) -> Result<Skill> {
    let id = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .context("A skill file has no name.")?;
    let text =
        std::fs::read_to_string(path).with_context(|| format!("Could not read the skill {id}."))?;
    let (name, description, body) = parse(&text);
    Ok(Skill {
        info: SkillInfo {
            name: name.unwrap_or_else(|| id.clone()),
            id,
            description: description.unwrap_or_default(),
            built_in: false,
            updated_at: modified_ms(path),
        },
        body,
    })
}

fn own_paths(ws: &Workspace) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(store(ws))
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    paths.retain(|p| p.extension().is_some_and(|e| e == "md") && p.is_file());
    paths.sort();
    paths
}

fn own(ws: &Workspace) -> Vec<Skill> {
    own_paths(ws)
        .iter()
        .filter_map(|p| read_own(p).ok())
        .collect()
}

/// Every skill: the built-in ones first, then people's own by name.
pub fn list(ws: &Workspace) -> Vec<SkillInfo> {
    let mut mine: Vec<SkillInfo> = own(ws).into_iter().map(|s| s.info).collect();
    mine.sort_by_key(|s| s.name.to_lowercase());
    BUILT_IN
        .iter()
        .map(|(id, name, description)| SkillInfo {
            id: (*id).into(),
            name: (*name).into(),
            description: (*description).into(),
            built_in: true,
            updated_at: 0,
        })
        .chain(mine)
        .collect()
}

/// One skill with its instructions.
///
/// # Errors
/// There is no skill with that id.
pub fn read(ws: &Workspace, id: &str) -> Result<Skill> {
    if let Some((_, name, description)) = BUILT_IN.iter().find(|(b, ..)| *b == id) {
        return Ok(Skill {
            info: SkillInfo {
                id: id.into(),
                name: (*name).into(),
                description: (*description).into(),
                built_in: true,
                updated_at: 0,
            },
            body: built_in_text(id).unwrap_or_default().to_string(),
        });
    }
    let path = own_path(ws, id)?;
    ensure!(path.is_file(), "That skill is not there any more.");
    read_own(&path)
}

fn own_path(ws: &Workspace, id: &str) -> Result<PathBuf> {
    ensure!(!id.is_empty() && slug(id) == id, "Invalid skill name.");
    Ok(store(ws).join(format!("{id}.md")))
}

fn is_taken(ws: &Workspace, id: &str) -> bool {
    BUILT_IN.iter().any(|(b, ..)| *b == id) || own_path(ws, id).is_ok_and(|p| p.is_file())
}

/// The first free id for `name`: "name", then "name-2", "name-3"…
fn free_id(ws: &Workspace, name: &str) -> Result<String> {
    let base = slug(name);
    ensure!(
        !base.is_empty(),
        "Give the skill a name with letters or digits."
    );
    let mut id = base.clone();
    let mut n = 2;
    while is_taken(ws, &id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    Ok(id)
}

/// Save a skill: a new one when `id` is `None`, else that skill (renamed when
/// its name changed).
///
/// # Errors
/// The name is empty or taken by another skill, the skill is built in, or the
/// file cannot be written.
pub fn save(ws: &Workspace, id: Option<&str>, draft: &SkillDraft) -> Result<SkillInfo> {
    ensure!(!draft.name.trim().is_empty(), "Give the skill a name.");
    ensure!(
        !draft.description.trim().is_empty(),
        "Say when to use the skill: the AI chooses skills by their description."
    );
    let wanted = slug(&draft.name);
    ensure!(
        !wanted.is_empty(),
        "Give the skill a name with letters or digits."
    );
    if let Some(id) = id {
        ensure!(
            !BUILT_IN.iter().any(|(b, ..)| *b == id),
            "Built-in skills cannot be changed. Duplicate it to make your own."
        );
        ensure!(
            own_path(ws, id)?.is_file(),
            "That skill is not there any more."
        );
    }
    if id != Some(wanted.as_str()) && is_taken(ws, &wanted) {
        bail!("A skill named {wanted} already exists. Choose another name.");
    }
    std::fs::create_dir_all(store(ws))?;
    let path = own_path(ws, &wanted)?;
    write_atomic(&path, render(draft).as_bytes())?;
    if let Some(old) = id.filter(|old| *old != wanted) {
        std::fs::remove_file(own_path(ws, old)?)?;
    }
    Ok(read_own(&path)?.info)
}

/// Delete one of people's own skills.
///
/// # Errors
/// The skill is built in or not there.
pub fn delete(ws: &Workspace, id: &str) -> Result<()> {
    ensure!(
        !BUILT_IN.iter().any(|(b, ..)| *b == id),
        "Built-in skills cannot be deleted."
    );
    std::fs::remove_file(own_path(ws, id)?).context("That skill is not there any more.")
}

/// Copy any skill into people's own, under a free name, to change it.
///
/// # Errors
/// There is no skill with that id, or the copy cannot be written.
pub fn duplicate(ws: &Workspace, id: &str) -> Result<SkillInfo> {
    let skill = read(ws, id)?;
    let name = format!("{} copy", skill.info.name);
    let new_id = free_id(ws, &name)?;
    std::fs::create_dir_all(store(ws))?;
    let path = own_path(ws, &new_id)?;
    write_atomic(
        &path,
        render(&SkillDraft {
            name,
            description: skill.info.description,
            body: skill.body,
        })
        .as_bytes(),
    )?;
    Ok(read_own(&path)?.info)
}

/// Add a skill shared as a file: a `.md` file, or a folder holding `SKILL.md`
/// (a Claude Code skill). A name already taken gets a number.
///
/// # Errors
/// The file cannot be read or holds no instructions.
pub fn import(ws: &Workspace, path: &Path) -> Result<SkillInfo> {
    let file = if path.is_dir() {
        path.join("SKILL.md")
    } else {
        path.to_path_buf()
    };
    let text = std::fs::read_to_string(&file)
        .with_context(|| format!("Could not read {}.", file.display()))?;
    let (name, description, body) = parse(&text);
    ensure!(!body.trim().is_empty(), "This file holds no instructions.");
    let fallback = if path.is_dir() { path } else { &file };
    let name = name.unwrap_or_else(|| {
        fallback
            .file_stem()
            .map(|s| s.to_string_lossy().replace(['-', '_'], " "))
            .unwrap_or_else(|| "Imported skill".into())
    });
    let id = free_id(ws, &name)?;
    std::fs::create_dir_all(store(ws))?;
    let target = own_path(ws, &id)?;
    write_atomic(
        &target,
        render(&SkillDraft {
            name,
            description: description.unwrap_or_default(),
            body,
        })
        .as_bytes(),
    )?;
    Ok(read_own(&target)?.info)
}

/// Write a skill to `dest` as a file others can import.
///
/// # Errors
/// There is no skill with that id, or the file cannot be written.
pub fn export(ws: &Workspace, id: &str, dest: &Path) -> Result<()> {
    let skill = read(ws, id)?;
    std::fs::write(
        dest,
        render(&SkillDraft {
            name: skill.info.name,
            description: skill.info.description,
            body: skill.body,
        }),
    )
    .with_context(|| format!("Could not write {}.", dest.display()))
}

/// Give a session people's own skills: each as `skills/<id>.md`, with an index
/// the AI reads. Skills deleted since are removed.
///
/// # Errors
/// The session folder cannot be written.
pub fn install(ws: &Workspace, session_dir: &Path) -> Result<()> {
    let dir = session_dir.join(SESSION_DIR);
    let skills = own(ws);
    if skills.is_empty() {
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir)?;
        }
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    let keep: Vec<String> = skills.iter().map(|s| format!("{}.md", s.info.id)).collect();
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != INDEX && !keep.contains(&name) {
            std::fs::remove_file(entry.path())?;
        }
    }
    let mut index = String::from(
        "# Your team's skills\n\nRead a skill with your Read tool when its description fits the request.\n\n",
    );
    for s in &skills {
        let path = dir.join(format!("{}.md", s.info.id));
        let text = render(&SkillDraft {
            name: s.info.name.clone(),
            description: s.info.description.clone(),
            body: s.body.clone(),
        });
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            write_atomic(&path, text.as_bytes())?;
        }
        index.push_str(&format!(
            "- `{SESSION_DIR}/{}.md`: {}\n",
            s.info.id, s.info.description
        ));
    }
    write_atomic(&dir.join(INDEX), index.as_bytes())
}

/// What the AI is asked when someone describes a skill they want written.
pub fn writing_prompt(request: &str) -> String {
    format!(
        "Write a skill for an AI assistant that helps Odoo functional consultants write specs. \
A skill is instructions the assistant follows for one kind of work.\n\n\
What the skill should do, as the consultant described it:\n{request}\n\n\
Answer with the skill file only, nothing before or after it, in this exact form:\n\
---\nname: <a short name in sentence case>\ndescription: <one sentence: when to use this skill>\n---\n\n\
<the instructions in Markdown: short steps and rules, concrete, about Odoo; no client names>"
    )
}

/// The skill in the AI's answer to [`writing_prompt`].
///
/// # Errors
/// The answer holds no skill.
pub fn parse_written(answer: &str) -> Result<SkillDraft> {
    // The answer may be wrapped in a code fence.
    let start = answer
        .find("---")
        .context("The AI did not write a skill. Try again.")?;
    let text = answer[start..]
        .trim_end()
        .trim_end_matches("```")
        .trim_end();
    let (name, description, body) = parse(text);
    let (Some(name), Some(description)) = (name, description) else {
        bail!("The AI did not write a skill. Try again.");
    };
    ensure!(
        !body.trim().is_empty(),
        "The AI did not write a skill. Try again."
    );
    Ok(SkillDraft {
        name,
        description,
        body: body.trim().to_string(),
    })
}

/// Where a session finds a skill: `guides/<id>.md` or `skills/<id>.md`.
fn session_path(ws: &Workspace, id: &str) -> Option<String> {
    if BUILT_IN.iter().any(|(b, ..)| *b == id) {
        return Some(format!("{}/{id}.md", crate::guides::DIR));
    }
    own_path(ws, id)
        .ok()
        .filter(|p| p.is_file())
        .map(|_| format!("{SESSION_DIR}/{id}.md"))
}

/// The line telling the AI to follow the skills a message names with `/id`,
/// in order, once each; `None` when it names none.
pub fn requested(ws: &Workspace, text: &str) -> Option<String> {
    let mut paths: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let Some(id) = word.strip_prefix('/') else {
            continue;
        };
        let id = id.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        if let Some(path) = session_path(ws, id) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    (!paths.is_empty()).then(|| {
        let list = paths
            .iter()
            .map(|p| format!("`{p}`"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("[Skills asked for: read {list} with your Read tool first and follow them for this message.]")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_skill_has_its_guide() {
        for (id, ..) in BUILT_IN {
            assert!(built_in_text(id).is_some(), "{id} has no guide");
        }
        assert_eq!(BUILT_IN.len(), crate::guides::GUIDES.len());
    }

    #[test]
    fn a_written_skill_is_read_from_the_ai_s_answer() {
        let answer = "```markdown\n---\nname: Returns\ndescription: Customer returns to the right warehouse.\n---\n\n1. Check the route.\n```\n";
        let d = parse_written(answer).unwrap();
        assert_eq!(
            (d.name.as_str(), d.description.as_str(), d.body.as_str()),
            (
                "Returns",
                "Customer returns to the right warehouse.",
                "1. Check the route."
            )
        );
        assert!(parse_written("Sorry, I cannot.").is_err());
        assert!(writing_prompt("returns").contains("returns"));
    }

    #[test]
    fn names_become_tokens() {
        assert_eq!(slug("Stock valuation check"), "stock-valuation-check");
        assert_eq!(slug("  Odoo.sh / risks!  "), "odoo-sh-risks");
        assert_eq!(slug("!!"), "");
    }

    #[test]
    fn front_matter_is_read_and_files_without_it_are_all_body() {
        let (n, d, b) =
            parse("---\nname: Pricing\ndescription: \"Price lists\"\n---\n\nUse lists.\n");
        assert_eq!(
            (n.as_deref(), d.as_deref(), b.as_str()),
            (Some("Pricing"), Some("Price lists"), "Use lists.\n")
        );
        let (n, _, b) = parse("# Just text");
        assert_eq!((n, b.as_str()), (None, "# Just text"));
    }
}
