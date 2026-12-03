mod commands;
mod console;
mod drafts;
mod gpu;
#[cfg(all(test, feature = "integration"))]
mod integration_tests;
mod secrets_keyring;
mod state;

use std::sync::Arc;

use databuntu_core::ConnectionStore;
use tauri::Manager;

use crate::secrets_keyring::KeyringStore;
use crate::state::{AppState, connections_file, data_dir};

pub fn apply_gpu_workarounds() {
    gpu::apply();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let store = ConnectionStore::new(connections_file()?);
            let state = AppState::new(store, Box::new(KeyringStore::system()), data_dir()?);
            if let Some(notice) = state.startup_notice() {
                log::warn!("{notice}");
            }
            app.manage(Arc::new(state));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::status::app_status,
            commands::connections::connections_list,
            commands::connections::connections_parse_uri,
            commands::connections::connections_save,
            commands::connections::connections_delete,
            commands::connections::connections_test,
            commands::connections::connections_connect,
            commands::connections::connections_disconnect,
            commands::catalog::catalog_children,
            commands::catalog::catalog_completion,
            commands::console::query_run,
            commands::console::query_cancel,
            commands::console::console_close,
            commands::console::console_save_draft,
            commands::console::console_list_drafts,
            commands::console::history_list,
            commands::console::history_clear,
            commands::table::table_meta,
            commands::table::table_page,
            commands::table::table_cell,
            commands::table::table_cancel,
            commands::table::table_preview,
            commands::table::table_apply,
        ])
        .run(tauri::generate_context!())
        .expect("error while running databuntu");
}
