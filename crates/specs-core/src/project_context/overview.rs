use super::{files_dir, plain_name, read};
use crate::workspace::Workspace;
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::fs;
use std::path::Path;

/// Everything a project holds, for its page: each session's drawing and every file.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectOverview {
    pub drawings: Vec<Drawing>,
    pub files: Vec<ProjectFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Drawing {
    pub session_id: String,
    pub title: String,
    /// Unix time in milliseconds.
    #[ts(type = "number")]
    pub updated_at: u64,
    pub elements: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectFile {
    /// The file as kept, e.g. "quotation.md".
    pub name: String,
    /// As the person knows it, e.g. "quotation.pdf".
    pub shown: String,
    /// The session it was attached in; `None` for the project's own files.
    pub session_id: Option<String>,
    pub session_title: Option<String>,
    #[ts(type = "number")]
    pub bytes: u64,
}

/// A file's content for the viewer: text, or a picture as a data URL.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileContent {
    pub text: Option<String>,
    pub image: Option<String>,
}

pub fn overview(ws: &Workspace, project: &str) -> Result<ProjectOverview> {
    let sessions = ws
        .list()?
        .into_iter()
        .find(|p| p.name == project)
        .map(|p| p.sessions)
        .unwrap_or_default();
    let mut drawings = Vec::new();
    let project_files = files_dir(ws, project)?;
    let mut files: Vec<ProjectFile> = read(ws, project)?
        .files
        .into_iter()
        .map(|f| ProjectFile {
            shown: shown_name(&project_files.join(&f.name), &f.name),
            name: f.name,
            session_id: None,
            session_title: None,
            bytes: f.bytes,
        })
        .collect();
    for s in &sessions {
        let Ok(dir) = ws.session_dir(&s.id) else {
            continue;
        };
        let elements = ws
            .read_scene(&s.id)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|scene| {
                scene["elements"].as_array().map(|elements| {
                    elements
                        .iter()
                        .filter(|element| element["isDeleted"].as_bool() != Some(true))
                        .count() as u32
                })
            })
            .unwrap_or(0);
        if elements > 0 {
            drawings.push(Drawing {
                session_id: s.id.clone(),
                title: s.title.clone(),
                updated_at: s.updated_at,
                elements,
            });
        }
        let Ok(entries) = fs::read_dir(dir.join(crate::attachments::FOLDER)) else {
            continue;
        };
        let mut own: Vec<ProjectFile> = entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter(|e| {
                !e.file_name()
                    .to_string_lossy()
                    .ends_with(crate::attachments::LAYOUT_SUFFIX)
            })
            .map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                ProjectFile {
                    shown: shown_name(&e.path(), &name),
                    name,
                    session_id: Some(s.id.clone()),
                    session_title: Some(s.title.clone()),
                    bytes: e.metadata().map(|m| m.len()).unwrap_or(0),
                }
            })
            .collect();
        own.sort_by(|a, b| a.name.cmp(&b.name));
        files.extend(own);
    }
    Ok(ProjectOverview { drawings, files })
}

/// A PDF or spreadsheet kept as text starts with "# <its name>".
fn shown_name(path: &Path, name: &str) -> String {
    if name.ends_with(".md") {
        if let Some(first) = fs::read_to_string(path)
            .ok()
            .and_then(|t| t.lines().next().map(str::to_string))
        {
            if let Some(original) = first.strip_prefix("# ") {
                let lower = original.to_lowercase();
                if lower
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| ext != "md" && !ext.contains(' '))
                {
                    return original.to_string();
                }
            }
        }
    }
    name.to_string()
}

/// Open a project file, or a session's when `session` is given.
pub fn open_file(
    ws: &Workspace,
    project: &str,
    session: Option<&str>,
    name: &str,
) -> Result<FileContent> {
    let name = plain_name(name)?;
    let folder = match session {
        Some(id) => ws.session_dir(id)?.join(crate::attachments::FOLDER),
        None => files_dir(ws, project)?,
    };
    let path = folder.join(name);
    ensure!(path.is_file(), "That file is not there any more.");
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    };
    Ok(match mime {
        Some(mime) => {
            use base64::Engine;
            let data = base64::engine::general_purpose::STANDARD.encode(fs::read(&path)?);
            FileContent {
                text: None,
                image: Some(format!("data:{mime};base64,{data}")),
            }
        }
        None => FileContent {
            text: Some(fs::read_to_string(&path).context("This file is not text.")?),
            image: None,
        },
    })
}
