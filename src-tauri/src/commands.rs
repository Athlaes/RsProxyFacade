use display_error_chain::ErrorChainExt;
use serde::Deserialize;
use tauri::{AppHandle, State};
use tokio::sync::Mutex;
use tracing::{error, warn};

use crate::{
    AppState, ExecutionStatus,
    connection_test::ConnectionTestResult,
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
pub async fn test_connection(state: State<'_, Mutex<AppState>>, url: String) -> Result<ConnectionTestResult, String> {
    let proxy = state.lock().await.proxy_address().ok_or_else(|| {
        warn!("Connection test requested while the local proxy is stopped");
        "Start the local proxy first."
    })?;
    crate::connection_test::probe(crate::system::connectable_address(proxy), &url).await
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
        error!(error = %err.chain(), "Cannot save preferences");
        err.to_string()
    })?;

    let mut state = state.lock().await;
    state.preferences = preferences;

    Ok("Preferences saved sucessfully".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::Manager;
    use tokio::net::TcpListener;

    #[tokio::test(flavor = "multi_thread")]
    async fn connection_test_uses_the_running_proxy_and_reports_the_origin_status() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let app = tauri::test::mock_app();
        app.manage(Mutex::new(AppState::new(Preferences::default())));
        let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/health", origin.local_addr().unwrap());
        assert_eq!(
            test_connection(app.state(), url.clone()).await.unwrap_err(),
            "Start the local proxy first."
        );
        start_proxy_server(
            app.state(),
            ProxyServerCommand {
                host: "127.0.0.1".into(),
                port: 0,
                proxy_mode: ProxyModeCommand::Direct,
            },
        )
        .await
        .unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = origin.accept().await.unwrap();
            let mut reader = BufReader::new(socket);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert_eq!(line, "GET /health HTTP/1.1\r\n");
            reader
                .get_mut()
                .write_all(b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        });
        let result = test_connection(app.state(), url).await.unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({"stage": "httpRequest", "status": 503})
        );
        server.await.unwrap();
        stop_proxy_server(app.state()).await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn proxy_commands_publish_status_and_release_the_listener() {
        let app = tauri::test::mock_app();
        app.manage(Mutex::new(AppState::new(Preferences::default())));
        assert!(matches!(
            proxy_server_status(app.state()).await.unwrap(),
            ExecutionStatus::Fail
        ));
        let config = start_proxy_server(
            app.state(),
            ProxyServerCommand {
                host: "127.0.0.1".into(),
                port: 0,
                proxy_mode: ProxyModeCommand::Direct,
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            proxy_server_status(app.state()).await.unwrap(),
            ExecutionStatus::Success
        ));
        stop_proxy_server(app.state()).await.unwrap();
        let _listener = TcpListener::bind(("127.0.0.1", config.port)).await.unwrap();
        assert!(stop_proxy_server(app.state()).await.unwrap().contains("no proxy"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pac_commands_report_failed_restart_after_source_removal() {
        let app = tauri::test::mock_app();
        app.manage(Mutex::new(AppState::new(Preferences::default())));
        let path = std::env::temp_dir().join(format!("rs-command-{}.pac", std::process::id()));
        let script = "function FindProxyForURL(url, host) { return 'DIRECT'; }";
        std::fs::write(&path, script).unwrap();
        let config = |pac_url| PacServerCommand {
            host: "127.0.0.1".into(),
            port: 0,
            pac_url,
        };
        let local = tauri::Url::from_file_path(&path).unwrap().to_string();
        let started = start_proxy_pac_server(app.state(), config(local.clone())).await;
        std::fs::remove_file(path).unwrap();
        started.unwrap();
        assert!(matches!(
            proxy_pac_server_status(app.state()).await.unwrap(),
            ExecutionStatus::Success
        ));
        stop_proxy_pac_server(app.state()).await.unwrap();
        assert!(start_proxy_pac_server(app.state(), config(local)).await.is_err());
        assert!(matches!(
            proxy_pac_server_status(app.state()).await.unwrap(),
            ExecutionStatus::Fail
        ));
        assert!(stop_proxy_pac_server(app.state()).await.unwrap().contains("no proxy"));
    }
}
