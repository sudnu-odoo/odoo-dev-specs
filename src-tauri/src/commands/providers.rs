use super::{blocking, AppState, CmdResult};
use specs_core::models;
use specs_core::providers::Provider;
use specs_core::providers::{self, ProviderStatus};
use tauri::State;

/// The models of every provider, for the chat's model picker. A provider that is not
/// ready (not installed, not logged in) is listed with its models locked.
#[tauri::command]
pub async fn list_models(state: State<'_, AppState>) -> CmdResult<Vec<models::Model>> {
    let statuses = provider_statuses(&state).await?;
    let claude = claude_models(&state, &statuses).await;
    Ok(models::all_models(
        |provider| statuses.iter().any(|s| s.provider == provider && s.ready()),
        claude,
    ))
}

/// What the installed Claude Code lists (as Orca shows it), asked once per build of
/// the CLI; none when it is missing or cannot say, and the app's own list is used.
async fn claude_models(
    state: &AppState,
    statuses: &[ProviderStatus],
) -> Option<Vec<models::Model>> {
    let program = statuses
        .iter()
        .find(|s| s.provider == Provider::Claude && s.ready())?
        .program
        .clone()?;
    let modified = std::fs::metadata(&program).and_then(|m| m.modified()).ok();
    let build = (program.clone(), modified);
    if let Some(known) = state.claude_models_for(&build) {
        return Some(known);
    }
    let listed = blocking(move || specs_core::claude::catalog::list_models(&program))
        .await
        .ok()?
        .ok()?;
    state.remember_claude_models(build, listed.clone());
    Some(listed)
}

#[tauri::command]
pub async fn provider_status(state: State<'_, AppState>) -> CmdResult<Vec<ProviderStatus>> {
    provider_statuses(&state).await
}

/// Checking runs the CLIs (up to a second or two), so keep it off the UI thread.
pub(super) async fn provider_statuses(state: &AppState) -> CmdResult<Vec<ProviderStatus>> {
    let machine = state.machine.clone();
    let statuses = blocking(move || (machine.assistants)()).await?;
    state.remember_assistants(statuses.clone());
    Ok(statuses)
}

/// Open the provider's login in a terminal window. The UI re-checks the status
/// when the user comes back to the app.
#[tauri::command]
pub async fn login_provider(state: State<'_, AppState>, provider: Provider) -> CmdResult<()> {
    let statuses = provider_statuses(&state).await?;
    let status = statuses
        .iter()
        .find(|s| s.provider == provider)
        .ok_or("Unknown assistant.")?;
    let program = status
        .program
        .as_ref()
        .ok_or_else(|| format!("{} is not installed on this computer.", status.name))?;
    (state.machine.launch)(&providers::login_command(provider, program))
}
