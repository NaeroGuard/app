mod bridge;
mod commands;

use std::path::PathBuf;
use tauri::{Emitter, Manager};

pub use bridge::run_native_host;

/// Unix socket path used by the native-messaging host to reach a running app.
/// Unix only in practice — on Windows the host talks to the app through the
/// durable state file instead (see `bridge::forward_or_local`); the path
/// is still returned so `main.rs` keeps one call site.
pub fn bridge_socket_path() -> PathBuf {
    bridge::default_app_data().join("bridge.sock")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_persisted_scope::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(tauri_plugin_log::log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_http::init())
        .plugin(
            tauri_plugin_sql::Builder::new()
                .add_migrations(
                    "sqlite:naeroguard.db",
                    vec![
                        tauri_plugin_sql::Migration {
                            version: 1,
                            description: "init schema",
                            sql: "CREATE TABLE IF NOT EXISTS subscriptions (url TEXT PRIMARY KEY NOT NULL);\
                                   \nCREATE TABLE IF NOT EXISTS custom_rules (rule TEXT PRIMARY KEY NOT NULL);",
                            kind: tauri_plugin_sql::MigrationKind::Up,
                        },
                        tauri_plugin_sql::Migration {
                            version: 2,
                            description: "list enabled flag + whitelist table",
                            sql: "ALTER TABLE subscriptions ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1;\
                                   \nCREATE TABLE IF NOT EXISTS whitelist_rules (rule TEXT PRIMARY KEY NOT NULL);",
                            kind: tauri_plugin_sql::MigrationKind::Up,
                        },
                    ],
                )
                .build(),
        );

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    {
        builder = builder.plugin(tauri_plugin_autostart::Builder::new().build());
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        builder = builder
            .plugin(tauri_plugin_biometric::init())
            .plugin(tauri_plugin_haptics::init());
    }

    builder
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::update_filters,
            commands::check_domain,
            commands::get_whitelist,
            commands::set_whitelist,
            commands::detect_browsers,
            commands::list_well_known_host_paths,
            commands::list_custom_host_paths,
            commands::add_custom_host_path,
            commands::remove_custom_host_path,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let app_data = app
                .path()
                .app_data_dir()
                .map_err(|e| e.to_string())?;
            let store = bridge::WhitelistStore::open(&app_data);
            let sock = app_data.join("bridge.sock");

            // Live channel for native-messaging host → running app.
            if let Err(e) = bridge::start_socket_server(store.clone(), &sock) {
                log::warn!("bridge socket failed: {e}");
            }

            // Register host manifests so Chrome/Firefox can spawn us.
            match bridge::install_host_manifests() {
                Ok(files) => {
                    for f in files {
                        log::info!("native host manifest: {}", f.display());
                    }
                }
                Err(e) => log::warn!("native host manifest install failed: {e}"),
            }

            // Seed managed state from the durable bridge file.
            {
                let state = app.state::<commands::AppState>();
                *state.whitelist.lock().map_err(|e| e.to_string())? = store.get();
            }

            // Push whitelist updates out to the webview.
            let store_for_events = store.clone();
            std::thread::spawn(move || {
                let mut last = store_for_events.get();
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    let now = store_for_events.get();
                    if now != last {
                        last = now.clone();
                        let _ = handle.emit("whitelist-changed", now);
                    }
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
