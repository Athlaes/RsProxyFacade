use display_error_chain::ErrorChainExt;
use serde::Deserialize;
use tauri::{AppHandle, State};
use tokio::sync::Mutex;
use tracing::{error, warn};

use crate::{
    AppState, ExecutionStatus,
    preferences::{self, Preferences},
    proxy::server::ProxyServerConfig,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PacServerCommand {
    pub host: String,
    pub port: u16,
    pub pac_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyServerCommand {
    pub host: String,
    pub port: u16,
    pub proxy_mode: ProxyModeCommand,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyModeCommand {
    Direct,
    System,
    Manual { host: String, port: u16, bypass: String },
    Pac { url: String },
}

#[tauri::command]
pub async fn start_proxy_server(
    state: State<'_, Mutex<AppState>>,
    config: ProxyServerCommand,
) -> Result<ProxyServerConfig, String> {
    state.lock().await.start_proxy_server(config).await
}

#[tauri::command]
pub async fn stop_proxy_server(state: State<'_, Mutex<AppState>>) -> Result<String, String> {
    if !state.lock().await.stop_proxy_server().await? {
        let message = "Proxy server stopped command received but no proxy found started.";
        warn!(message);
        return Ok(message.to_string());
    }

    Ok("Proxy server stopped sucessfully".to_string())
}

#[tauri::command]
pub async fn proxy_server_status(state: State<'_, Mutex<AppState>>) -> Result<ExecutionStatus, ()> {
    Ok(state.lock().await.proxy_server_status())
}

#[tauri::command]
pub async fn start_proxy_pac_server(
    state: State<'_, Mutex<AppState>>,
    config: PacServerCommand,
) -> Result<String, String> {
    state.lock().await.start_pac_server(config).await?;
    Ok("Pac server started successfully".to_string())
}

#[tauri::command]
pub async fn stop_proxy_pac_server(state: State<'_, Mutex<AppState>>) -> Result<String, String> {
    if !state.lock().await.stop_pac_server().await? {
        let message = "Proxy pac server stopped command received but no proxy found started.";
        warn!(message);
        return Ok(message.to_string());
    }

    Ok("Proxy server stopped sucessfully".to_string())
}

#[tauri::command]
pub async fn proxy_pac_server_status(state: State<'_, Mutex<AppState>>) -> Result<ExecutionStatus, ()> {
    Ok(state.lock().await.pac_server_status())
}

#[tauri::command]
pub async fn get_app_preferences(state: State<'_, Mutex<AppState>>) -> Result<Preferences, String> {
    Ok(state.lock().await.preferences.clone())
}

#[tauri::command]
pub async fn save_app_preferences(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    preferences: Preferences,
) -> Result<String, String> {
    preferences::save_preferences(&app, &preferences).await.map_err(|err| {
        error!("{}", err.chain());
        err.to_string()
    })?;

    let mut state = state.lock().await;
    state.preferences = preferences;

    Ok("Preferences saved sucessfully".to_string())
}
