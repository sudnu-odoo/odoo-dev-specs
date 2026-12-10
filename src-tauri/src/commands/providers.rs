use super::{AppState, CmdResult};
use specs_core::models;
use specs_core::providers::{self, ProviderStatus};
use specs_core::settings::Provider;
use tauri::State;

/// The models of every provider, for the chat's model picker. A provider that is not
/// ready (not installed, not logged in) is listed with its models locked.
#[tauri::command]
pub async fn list_models(state: State<'_, AppState>) -> CmdResult<Vec<models::Model>> {
    let statuses = provider_statuses(&state).await?;
    Ok(models::all_models(|provider| {
        statuses.iter().any(|s| s.provider == provider && s.ready())
    }))
}

#[tauri::command]
pub async fn provider_status(state: State<'_, AppState>) -> CmdResult<Vec<ProviderStatus>> {
    provider_statuses(&state).await
}

/// Checking runs the CLIs (up to a second or two), so keep it off the UI thread.
pub(super) async fn provider_statuses(state: &AppState) -> CmdResult<Vec<ProviderStatus>> {
    let check = state.providers.clone();
    let statuses = tauri::async_runtime::spawn_blocking(move || check())
        .await
        .map_err(|e| e.to_string())?;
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
    (state.launch)(&providers::login_command(provider, program))
}
