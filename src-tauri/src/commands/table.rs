use std::sync::Arc;

use databuntu_core::{
    ApplyResult, ColumnValue, CoreResult, PageRequest, RowChange, TableMeta, TablePage, TableRef,
};
use tauri::State;
use uuid::Uuid;

use crate::state::AppState;

pub async fn meta(
    state: &AppState,
    id: Uuid,
    database: &str,
    table: &TableRef,
) -> CoreResult<TableMeta> {
    state
        .session_for(id, Some(database))
        .await?
        .table_meta(table)
        .await
}

pub async fn page(
    state: &AppState,
    tab_id: Uuid,
    id: Uuid,
    database: &str,
    table: &TableRef,
    request: &PageRequest,
) -> CoreResult<TablePage> {
    let meta = meta(state, id, database, table).await?;
    let session = state
        .consoles
        .session_for_tab(state, tab_id, id, database)
        .await?;
    let rows = session.table_page(&meta, table, request).await?;
    Ok(TablePage {
        columns: meta.columns.into_iter().map(|c| c.name).collect(),
        rows,
    })
}

pub async fn apply(
    state: &AppState,
    id: Uuid,
    database: &str,
    table: &TableRef,
    changes: &[RowChange],
) -> CoreResult<ApplyResult> {
    let session = state.open_console_session(id, database).await?;
    let meta = session.table_meta(table).await?;
    session.apply_changes(&meta, table, changes).await
}

#[tauri::command]
pub async fn table_meta(
    state: State<'_, Arc<AppState>>,
    id: Uuid,
    database: String,
    table: TableRef,
) -> CoreResult<TableMeta> {
    meta(&state, id, &database, &table).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_page(
    state: State<'_, Arc<AppState>>,
    tab_id: Uuid,
    id: Uuid,
    database: String,
    table: TableRef,
    request: PageRequest,
) -> CoreResult<TablePage> {
    page(&state, tab_id, id, &database, &table, &request).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_cell(
    state: State<'_, Arc<AppState>>,
    tab_id: Uuid,
    id: Uuid,
    database: String,
    table: TableRef,
    key: Vec<ColumnValue>,
    column: String,
) -> CoreResult<Option<String>> {
    let meta = meta(&state, id, &database, &table).await?;
    let session = state
        .consoles
        .session_for_tab(&state, tab_id, id, &database)
        .await?;
    session.table_cell(&meta, &table, &key, &column).await
}

#[tauri::command]
pub async fn table_cancel(state: State<'_, Arc<AppState>>, tab_id: Uuid) -> CoreResult<bool> {
    match state.consoles.session_of(tab_id).await {
        Some(session) => {
            session.cancel_on_server().await;
            Ok(true)
        }
        None => Ok(false),
    }
}

#[tauri::command]
pub async fn table_preview(
    state: State<'_, Arc<AppState>>,
    id: Uuid,
    database: String,
    table: TableRef,
    changes: Vec<RowChange>,
) -> CoreResult<String> {
    let meta = meta(&state, id, &database, &table).await?;
    databuntu_postgres::render_preview(&meta, &table, &changes)
}

#[tauri::command]
pub async fn table_apply(
    state: State<'_, Arc<AppState>>,
    id: Uuid,
    database: String,
    table: TableRef,
    changes: Vec<RowChange>,
) -> CoreResult<ApplyResult> {
    apply(&state, id, &database, &table, &changes).await
}
