use super::providers::provider_statuses;
use super::{user_error, AppState, CmdResult};
use serde::Serialize;
use specs_core::chat;
use specs_core::events::ChatEvent;
use specs_core::providers::ProviderStatus;
use tauri::{AppHandle, Emitter, Runtime, State};

/// Name of the event carrying [`ChatEventPayload`] to the UI.
pub const CHAT_EVENT: &str = "chat-event";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct ChatEventPayload {
    pub session_id: String,
    pub event: ChatEvent,
}

/// Start a turn in the background. Progress arrives as [`CHAT_EVENT`] events,
/// always ending with a `finished` event.
/// Async so the window never waits: on Linux a plain command runs on the thread
/// that draws the window.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the named top-level fields of the Tauri IPC request"
)]
pub async fn send_message<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    text: String,
    model: Option<String>,
    effort: Option<String>,
    attachments: Option<Vec<specs_core::attachments::Attachment>>,
) -> CmdResult<()> {
    let text = match attachments.as_deref() {
        Some(list) if !list.is_empty() => {
            format!("{text}\n\n{}", specs_core::attachments::mention(list))
        }
        _ => text,
    };
    let Some(base) = &state.claude else {
        return Err("The assistant is not set up.".into());
    };
    // Reserve before anything is persisted, so a rejected send changes nothing.
    let Some((reservation, cancel_rx)) = state.running.reserve_turn(&session_id) else {
        return Err("The assistant is still answering in this session.".into());
    };
    let meta = state
        .workspace
        .session(&project, &session_id)
        .map_err(user_error)?;
    let settings = state.settings.load();
    let prepare = |assistants: &[ProviderStatus]| {
        specs_core::turn::prepare_turn(
            base,
            &settings,
            assistants,
            specs_core::turn::TurnRequest {
                session: &meta,
                text: &text,
                model: model.clone(),
                effort: effort.clone(),
            },
        )
    };
    // A recent check is enough when the assistant was ready; if not, check again:
    // the person may have just logged in.
    let assistants = match state.recent_assistants() {
        Some(statuses) => statuses,
        None => provider_statuses(&state).await?,
    };
    let turn = match prepare(&assistants) {
        Ok(turn) => turn,
        Err(_) => prepare(&provider_statuses(&state).await?).map_err(user_error)?,
    };
    if let Some(provider) = turn.new_provider {
        state
            .workspace
            .set_provider(&project, &session_id, provider.id())
            .map_err(user_error)?;
    }
    let claude = turn.config;

    let workspace = state.workspace.clone();
    let turn_session = session_id.clone();
    let emit = move |event: ChatEvent| {
        let payload = ChatEventPayload {
            session_id: session_id.clone(),
            event,
        };
        let _ = app.emit(CHAT_EVENT, payload);
    };
    tauri::async_runtime::spawn(async move {
        let turn_emit = emit.clone();
        // A turn of its own, so a panic in it still frees the session and ends
        // with a `finished` event.
        let turn = tauri::async_runtime::spawn(async move {
            chat::send_message(
                &workspace,
                &project,
                &turn_session,
                &text,
                &claude,
                turn_emit,
                cancel_rx,
            )
            .await
            .map_err(|e| e.to_string())
        });
        let result = turn.await.map_err(|e| e.to_string()).and_then(|r| r);
        // Free the session before announcing the end, so the UI can send right away.
        drop(reservation);
        let last = result.unwrap_or_else(|message| ChatEvent::Finished {
            is_error: true,
            message: Some(message),
        });
        emit(last);
    });
    Ok(())
}

/// Attach a file (a PDF report) to the session: its text, with personal data
/// removed, and a small layout picture are kept for the AI; the file itself is not.
#[tauri::command]
pub async fn attach_file(
    state: State<'_, AppState>,
    project: String,
    session_id: String,
    path: std::path::PathBuf,
) -> CmdResult<specs_core::attachments::Attachment> {
    let dir = state
        .workspace
        .session_dir(&project, &session_id)
        .map_err(user_error)?;
    tauri::async_runtime::spawn_blocking(move || {
        specs_core::attachments::attach(&dir, &path, &Default::default())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(user_error)
}

/// Sessions whose assistant is answering right now, so the UI can offer Stop when
/// it opens one of them (also after the UI reloaded).
#[tauri::command]
pub fn running_sessions(state: State<'_, AppState>) -> Vec<String> {
    state.running.turns()
}

#[tauri::command]
pub fn cancel_turn(state: State<'_, AppState>, session_id: String) {
    state.running.cancel(&session_id);
}
