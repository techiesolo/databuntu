use std::sync::Arc;

use serde::Serialize;
use tauri::State;
use uuid::Uuid;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct AppStatus {
    pub secret_storage_available: bool,
    pub connections_file: String,
    pub startup_notice: Option<String>,
}

#[tauri::command]
pub async fn app_status(state: State<'_, Arc<AppState>>) -> Result<AppStatus, ()> {
    if let Err(err) = state.load_secret(Uuid::nil()).await {
        tracing::warn!(error = %err, "secret storage probe failed");
    }
    Ok(AppStatus {
        secret_storage_available: state.secret_storage_available(),
        connections_file: state.connections.path().display().to_string(),
        startup_notice: state.startup_notice().map(str::to_owned),
    })
}
