use display_error_chain::ErrorChainExt;
use serde::{Deserialize, Serialize};
use tauri::Manager;
use tokio::sync::Mutex;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use crate::{
    pac::server::ProxyPacServer,
    preferences::Preferences,
    proxy::server::ProxyServer,
};

mod commands;
mod pac;
mod pac_loader;
mod preferences;
mod proxy;
mod tray;

struct AppState {
    preferences: Preferences,
    proxy_server: Option<ProxyServer>,
    proxy_pac_server: Option<ProxyPacServer>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ExecutionStatus {
    Success,
    Fail,
    Warning,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .setup(|app| {
            let saved = preferences::load_preferences();
            let preferences = match saved {
                Ok(Some(preferences)) => {
                    if let Err(err) = preferences::applier::apply_preferences(app.handle(), &preferences) {
                        error!("{}", err.chain());
                    }
                    preferences
                }
                Ok(None) => Preferences::default(),
                Err(err) => {
                    error!("{}", err.chain());
                    Preferences::default()
                }
            };
            app.manage(Mutex::new(AppState {
                preferences,
                proxy_server: None,
                proxy_pac_server: None,
            }));
            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .on_tray_icon_event(tray::on_tray_icon_event)
        .on_menu_event(tray::on_menu_event)
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::start_proxy_server,
            commands::stop_proxy_server,
            commands::proxy_server_status,
            commands::start_proxy_pac_server,
            commands::stop_proxy_pac_server,
            commands::proxy_pac_server_status,
            commands::save_app_preferences,
            commands::get_app_preferences,
        ])
        .run(tauri::generate_context!())
        .expect("Error while running tauri application");
    info!("Application started successfully.")
}
