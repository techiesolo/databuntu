use std::sync::Arc;

use std::time::Instant;

use databuntu_core::{ConnectionConfig, CoreResult, Session};
use secrecy::{ExposeSecret, SecretString};
use serde::Serialize;
use tauri::State;
use uuid::Uuid;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ServerInfo {
    pub server_version: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ParsedConnectionUri {
    pub config: ConnectionConfig,
    pub password: Option<String>,
}

#[tauri::command]
pub fn connections_parse_uri(uri: String) -> CoreResult<ParsedConnectionUri> {
    let parsed = ConnectionConfig::from_uri(&uri)?;
    Ok(ParsedConnectionUri {
        config: parsed.config,
        password: parsed.password.map(|p| p.expose_secret().to_owned()),
    })
}

fn secret(password: Option<String>) -> Option<SecretString> {
    password.filter(|p| !p.is_empty()).map(SecretString::from)
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[tauri::command]
pub async fn connections_list(
    state: State<'_, Arc<AppState>>,
) -> CoreResult<Vec<ConnectionConfig>> {
    state.connections.list()
}

#[tauri::command]
pub async fn connections_save(
    state: State<'_, Arc<AppState>>,
    config: ConnectionConfig,
    password: Option<String>,
    save_password: bool,
) -> CoreResult<ConnectionConfig> {
    save(&state, config, password, save_password).await
}

pub async fn save(
    state: &AppState,
    config: ConnectionConfig,
    password: Option<String>,
    save_password: bool,
) -> CoreResult<ConnectionConfig> {
    let previous = state.connections.get(config.id).ok();
    let saved = state.connections.upsert(config)?;
    if previous.is_some_and(|p| !p.same_target(&saved)) && state.is_live(saved.id).await {
        state.disconnect(saved.id).await;
    }
    match (save_password, secret(password)) {
        (true, Some(password)) => state.store_secret(saved.id, password).await?,
        (true, None) => {}
        (false, _) => state.forget_secret(saved.id).await?,
    }
    Ok(saved)
}

#[tauri::command]
pub async fn connections_delete(state: State<'_, Arc<AppState>>, id: Uuid) -> CoreResult<()> {
    delete(&state, id).await
}

pub async fn delete(state: &AppState, id: Uuid) -> CoreResult<()> {
    state.disconnect(id).await;
    state.connections.remove(id)?;
    state.forget_secret(id).await
}

#[tauri::command]
pub async fn connections_test(
    state: State<'_, Arc<AppState>>,
    config: ConnectionConfig,
    password: Option<String>,
) -> CoreResult<ServerInfo> {
    let password = match secret(password) {
        Some(password) => Some(password),
        None => state.load_secret(config.id).await?,
    };
    let started = Instant::now();
    let session = AppState::open_session(&config, password).await?;
    Ok(ServerInfo {
        server_version: session.server_version().to_owned(),
        elapsed_ms: elapsed_ms(started),
    })
}

#[tauri::command]
pub async fn connections_connect(
    state: State<'_, Arc<AppState>>,
    id: Uuid,
    password: Option<String>,
) -> CoreResult<ServerInfo> {
    let started = Instant::now();
    let session = state.connect(id, secret(password)).await?;
    Ok(ServerInfo {
        server_version: session.server_version().to_owned(),
        elapsed_ms: elapsed_ms(started),
    })
}

#[tauri::command]
pub async fn connections_disconnect(state: State<'_, Arc<AppState>>, id: Uuid) -> CoreResult<()> {
    state.disconnect(id).await;
    Ok(())
}
