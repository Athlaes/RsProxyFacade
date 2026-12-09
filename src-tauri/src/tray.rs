use display_error_chain::ErrorChainExt;
use tauri::{AppHandle, Manager, Window, WindowEvent, tray::MouseButton};
use tokio::sync::Mutex;
use tracing::error;

use crate::AppState;

const TRAY_ID: &str = "main-tray";
const RESTORE_ID: &str = "restore-main-window";
const CLOSE_ID: &str = "close-app";

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" || !matches!(event, WindowEvent::Resized(_)) {
        return;
    }
    if !window.is_minimized().unwrap_or(false) {
        if window.is_visible().unwrap_or(false) {
            drop(window.app_handle().remove_tray_by_id(TRAY_ID));
        }
        return;
    }

    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        let state = window.state::<Mutex<AppState>>();
        if !state.lock().await.preferences.minimize_to_tray() {
            return;
        }

        let app = window.app_handle().clone();
        if let Err(err) = app.run_on_main_thread(move || {
            if let Err(err) = hide_minimized_window(&window) {
                error!(error = %err.chain(), "Impossible de réduire la fenêtre dans la zone de notification");
            }
        }) {
            error!(error = %err.chain(), "Impossible de planifier la réduction de la fenêtre");
        }
    });
}

fn hide_minimized_window(window: &Window) -> tauri::Result<()> {
    let app = window.app_handle();
    if !window.is_minimized()? || !window.is_visible()? {
        return Ok(());
    }
    if app.tray_by_id(TRAY_ID).is_none() {
        let menu = tauri::menu::MenuBuilder::new(app)
            .text(RESTORE_ID, "Open")
            .text(CLOSE_ID, "Close")
            .build()?;
        let mut builder = tauri::tray::TrayIconBuilder::with_id(TRAY_ID)
            .menu(&menu)
            .show_menu_on_left_click(true)
            .tooltip("rs-proxy-facade");
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        builder.build(app)?;
    }
    if let Err(err) = window.hide() {
        drop(app.remove_tray_by_id(TRAY_ID));
        return Err(err);
    }
    Ok(())
}

pub fn on_tray_icon_event(app: &AppHandle, event: tauri::tray::TrayIconEvent) {
    use tauri::tray::TrayIconEvent;

    if event.id().as_ref() == TRAY_ID
        && matches!(
            event,
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
        )
    {
        restore_main_window(app);
    }
}

pub fn on_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    if event.id().as_ref() == RESTORE_ID {
        restore_main_window(app);
    }
    if event.id().as_ref() == CLOSE_ID {
        kill_app(app);
    }
}

fn restore_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let result = window
            .show()
            .and_then(|()| window.unminimize())
            .and_then(|()| window.set_focus());
        match result {
            Ok(()) => drop(app.remove_tray_by_id(TRAY_ID)),
            Err(err) => error!(error = %err.chain(), "Impossible de restaurer la fenêtre"),
        }
    }
}

fn kill_app(app: &AppHandle) {
    app.exit(0);
}
