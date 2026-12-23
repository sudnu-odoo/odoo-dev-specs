use super::providers::provider_statuses;
use super::{blocking, with_workspace, AppState, CmdResult};
use specs_core::providers::Provider;
use specs_core::skills::{self, Skill, SkillDraft, SkillInfo};
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub async fn list_skills(state: State<'_, AppState>) -> CmdResult<Vec<SkillInfo>> {
    with_workspace(&state, |workspace| Ok(skills::list(workspace))).await
}

#[tauri::command]
pub async fn read_skill(state: State<'_, AppState>, id: String) -> CmdResult<Skill> {
    with_workspace(&state, move |workspace| skills::read(workspace, &id)).await
}

/// Save a new skill (`id` none) or change one of the person's own.
#[tauri::command]
pub async fn save_skill(
    state: State<'_, AppState>,
    id: Option<String>,
    draft: SkillDraft,
) -> CmdResult<SkillInfo> {
    with_workspace(&state, move |workspace| {
        skills::save(workspace, id.as_deref(), &draft)
    })
    .await
}

#[tauri::command]
pub async fn delete_skill(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    with_workspace(&state, move |workspace| skills::delete(workspace, &id)).await
}

#[tauri::command]
pub async fn duplicate_skill(state: State<'_, AppState>, id: String) -> CmdResult<SkillInfo> {
    with_workspace(&state, move |workspace| skills::duplicate(workspace, &id)).await
}

/// Add a skill shared as a `.md` file or a folder holding `SKILL.md`.
#[tauri::command]
pub async fn import_skill(state: State<'_, AppState>, path: PathBuf) -> CmdResult<SkillInfo> {
    with_workspace(&state, move |workspace| skills::import(workspace, &path)).await
}

#[tauri::command]
pub async fn export_skill(state: State<'_, AppState>, id: String, dest: PathBuf) -> CmdResult<()> {
    with_workspace(&state, move |workspace| {
        skills::export(workspace, &id, &dest)
    })
    .await
}

/// Ask Claude Code to write a skill from the person's description; the draft
/// opens in the form, nothing is saved until they save it.
#[tauri::command]
pub async fn write_skill_with_ai(
    state: State<'_, AppState>,
    request: String,
) -> CmdResult<SkillDraft> {
    let program = provider_statuses(&state)
        .await?
        .into_iter()
        .find(|s| s.provider == Provider::Claude && s.ready())
        .and_then(|s| s.program)
        .ok_or("Writing a skill with AI needs Claude Code, installed and logged in.")?;
    blocking(move || {
        let answer =
            specs_core::claude::one_shot::ask(&program, &skills::writing_prompt(&request))?;
        skills::parse_written(&answer)
    })
    .await?
    .map_err(|e| format!("{e:#}"))
}
