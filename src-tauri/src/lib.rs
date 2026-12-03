mod commands;
#[cfg(all(test, feature = "integration"))]
mod integration_tests;
mod secrets_keyring;
mod state;

use databuntu_core::ConnectionStore;
use tauri::Manager;

use crate::secrets_keyring::KeyringStore;
use crate::state::{AppState, connections_file};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let store = ConnectionStore::new(connections_file()?);
            let state = AppState::new(store, Box::new(KeyringStore::system()));
            if let Some(notice) = state.startup_notice() {
                log::warn!("{notice}");
            }
            app.manage(state);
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running databuntu");
}
