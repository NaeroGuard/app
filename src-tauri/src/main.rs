// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Chrome/Firefox spawn the binary with --native-messaging for stdio bridge.
    if std::env::args().any(|a| a == "--native-messaging") {
        let sock = app_lib::bridge_socket_path();
        app_lib::run_native_host(&sock);
        return;
    }
    app_lib::run();
}
