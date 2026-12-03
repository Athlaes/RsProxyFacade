use display_error_chain::ErrorChainExt;
use serde::{Deserialize, Serialize};
use tauri::{App, Manager};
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
    let preferences = startup_preferences(preferences::load_preferences(), |preferences| {
        preferences::applier::apply_preferences(app.handle(), preferences)
    });
    app.manage(Mutex::new(AppState::new(preferences)));
    Ok(())
}

fn startup_preferences(
    saved: Result<Option<Preferences>, preferences::PreferencesError>,
    apply: impl FnOnce(&Preferences) -> Result<(), preferences::applier::ApplierError>,
) -> Preferences {
    match saved {
        Ok(Some(preferences)) => {
            if let Err(err) = apply(&preferences) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_uses_defaults_when_preferences_are_missing_or_unreadable() {
        let unreadable = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        for saved in [Ok(None), Err(unreadable.into())] {
            let preferences = startup_preferences(saved, |_| panic!("no saved preferences to apply"));
            assert_eq!(
                serde_json::to_value(preferences).unwrap(),
                serde_json::to_value(Preferences::default()).unwrap()
            );
        }
    }

    #[test]
    fn startup_applies_and_keeps_saved_preferences() {
        let saved = Preferences { categories: Vec::new() };
        let mut applied = false;
        let preferences = startup_preferences(Ok(Some(saved)), |preferences| {
            assert!(preferences.categories.is_empty());
            applied = true;
            Ok(())
        });
        assert!(applied);
        assert!(preferences.categories.is_empty());
    }
}
