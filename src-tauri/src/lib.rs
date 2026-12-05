use display_error_chain::ErrorChainExt;
use serde::{Deserialize, Serialize};
use tauri::{App, AppHandle, Manager};
use tokio::sync::Mutex;
use tracing::error;
use tracing_subscriber::EnvFilter;

use crate::{app_state::AppState, preferences::Preferences};

mod app_state;
mod commands;
mod pac;
mod pac_loader;
mod preferences;
mod proxy;
mod system;
mod tray;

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
        .setup(setup_app)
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
        .build(tauri::generate_context!())
        .expect("Error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<Mutex<AppState>>();
                state.blocking_lock().restore_system_settings();
            }
        });
}

fn setup_app(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let preferences = startup_preferences(app.handle(), preferences::load_preferences());
    app.manage(Mutex::new(AppState::new(preferences)));
    Ok(())
}

fn startup_preferences(
    handle: &AppHandle,
    saved: Result<Option<Preferences>, preferences::PreferencesError>,
) -> Preferences {
    match saved {
        Ok(Some(preferences)) => {
            if let Err(err) = preferences::applier::apply_preferences(handle, &preferences) {
                error!("{}", err.chain());
            }
            preferences
        }
        Ok(None) => Preferences::default(),
        Err(err) => {
            error!("{}", err.chain());
            Preferences::default()
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn startup_loads_saved_preferences_and_falls_back_to_defaults() {
        let app = tauri::Builder::default()
            .any_thread()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let unreadable = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        for saved in [Ok(None), Err(unreadable.into())] {
            let preferences = startup_preferences(&app.handle(), saved);
            assert_eq!(
                serde_json::to_value(preferences).unwrap(),
                serde_json::to_value(Preferences::default()).unwrap()
            );
        }
        let mut saved = Preferences::default();
        saved.categories[0]
            .parameters
            .retain(|p| p.id == preferences::ParameterId::MinimizeToTray);
        saved.categories[0].parameters[0].value = preferences::ParameterValue::Bool(true);
        assert!(startup_preferences(app.handle(), Ok(Some(saved))).minimize_to_tray());
    }
}
