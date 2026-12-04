mod commands;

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
        .invoke_handler(tauri::generate_handler![
            commands::update_filters,
            commands::check_domain,
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
