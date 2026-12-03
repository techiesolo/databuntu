use std::sync::Arc;

use databuntu_core::{Catalog, CompletionSnapshot, CoreResult, MetaNode};
use tauri::State;
use uuid::Uuid;

use crate::state::AppState;

#[tauri::command]
pub async fn catalog_children(
    state: State<'_, Arc<AppState>>,
    id: Uuid,
    path: Vec<String>,
) -> CoreResult<Vec<MetaNode>> {
    children(&state, id, &path).await
}

pub async fn children(state: &AppState, id: Uuid, path: &[String]) -> CoreResult<Vec<MetaNode>> {
    match path.first() {
        None => {
            let session = state.session_for(id, None).await?;
            let databases = session.children(&[]).await?;
            Ok(databases
                .into_iter()
                .map(|node| MetaNode {
                    has_children: true,
                    ..node
                })
                .collect())
        }
        Some(database) => {
            let session = state.session_for(id, Some(database)).await?;
            session.children(path).await
        }
    }
}

#[tauri::command]
pub async fn catalog_completion(
    state: State<'_, Arc<AppState>>,
    id: Uuid,
    database: String,
) -> CoreResult<CompletionSnapshot> {
    state
        .session_for(id, Some(&database))
        .await?
        .completion_snapshot()
        .await
}
