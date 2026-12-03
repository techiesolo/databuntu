use std::sync::Arc;

use databuntu_core::{CoreError, CoreResult, ErrorKind, ExecuteOptions, HistoryEntry};
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};
use uuid::Uuid;

use crate::console::{ConsoleMessage, MessageSink, RunRequest, run};
use crate::drafts::ConsoleDraft;
use crate::state::AppState;

const MAX_HISTORY_PAGE: usize = 500;

struct ChannelSink(Channel<InvokeResponseBody>);

impl MessageSink for ChannelSink {
    fn send(&self, message: &ConsoleMessage) -> bool {
        match serde_json::to_vec(message) {
            Ok(bytes) => self.0.send(InvokeResponseBody::Raw(bytes)).is_ok(),
            Err(err) => {
                tracing::error!(error = %err, "could not encode console message");
                false
            }
        }
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn query_run(
    state: State<'_, Arc<AppState>>,
    tab_id: Uuid,
    connection_id: Uuid,
    database: String,
    sql: String,
    max_rows: Option<u64>,
    on_event: Channel<InvokeResponseBody>,
) -> CoreResult<Uuid> {
    if sql.trim().is_empty() {
        return Err(CoreError::new(ErrorKind::InvalidConfig, "nothing to run"));
    }
    let mut options = ExecuteOptions::default();
    if let Some(max_rows) = max_rows {
        options.max_rows = max_rows;
    }
    run(
        state.inner().clone(),
        RunRequest {
            tab_id,
            connection_id,
            database,
            sql,
            options,
        },
        ChannelSink(on_event),
    )
    .await
}

#[tauri::command]
pub async fn query_cancel(state: State<'_, Arc<AppState>>, tab_id: Uuid) -> CoreResult<bool> {
    Ok(state.consoles.cancel(tab_id).await)
}

#[tauri::command]
pub async fn console_close(state: State<'_, Arc<AppState>>, tab_id: Uuid) -> CoreResult<()> {
    state.drafts.delete(tab_id)?;
    state.consoles.close(tab_id).await
}

#[tauri::command]
pub async fn console_save_draft(
    state: State<'_, Arc<AppState>>,
    draft: ConsoleDraft,
) -> CoreResult<()> {
    state.drafts.save(&draft)
}

#[tauri::command]
pub async fn console_list_drafts(state: State<'_, Arc<AppState>>) -> CoreResult<Vec<ConsoleDraft>> {
    state.drafts.list()
}

#[tauri::command]
pub async fn history_list(
    state: State<'_, Arc<AppState>>,
    filter: String,
    limit: usize,
) -> CoreResult<Vec<HistoryEntry>> {
    state.history.search(&filter, limit.min(MAX_HISTORY_PAGE))
}

#[tauri::command]
pub async fn history_clear(state: State<'_, Arc<AppState>>) -> CoreResult<()> {
    state.history.clear()
}
