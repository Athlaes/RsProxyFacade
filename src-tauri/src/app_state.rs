use display_error_chain::ErrorChainExt;
use tracing::error;

use crate::{
    ExecutionStatus,
    commands::{PacServerCommand, ProxyServerCommand},
    pac::server::ProxyPacServer,
    preferences::{ParameterId, Preferences},
    proxy::server::{ProxyServer, ProxyServerConfig},
    system::{environment::ProxyEnvironment, proxy_settings::SystemPac},
};

pub(crate) struct AppState {
    system_pac: SystemPac,
    proxy_environment: ProxyEnvironment,
    pub(crate) preferences: Preferences,
    proxy_server: Option<ProxyServer>,
    proxy_pac_server: Option<ProxyPacServer>,
}

impl AppState {
    pub(crate) fn new(preferences: Preferences) -> Self {
        Self {
            system_pac: Default::default(),
            proxy_environment: Default::default(),
            preferences,
            proxy_server: None,
            proxy_pac_server: None,
        }
    }

    pub(crate) fn proxy_server_status(&self) -> ExecutionStatus {
        self.proxy_server
            .as_ref()
            .map(ProxyServer::proxy_status)
            .unwrap_or(ExecutionStatus::Fail)
    }

    pub(crate) async fn start_proxy_server(&mut self, config: ProxyServerCommand) -> Result<ProxyServerConfig, String> {
        self.stop_proxy_server().await?;
        let server = ProxyServer::new(config)
            .await
            .inspect_err(|err| error!("{}", err.chain()))
            .map_err(|err| err.to_string())?;

        let config_res = server.config.as_ref().clone();
        if self
            .preferences
            .enabled(ParameterId::SetSystemHttpEnvVarToRsProxyFacade)
        {
            tokio::task::block_in_place(|| self.proxy_environment.apply(server.listener_address()))
                .map_err(|e| e.to_string())?;
        }
        self.proxy_server = Some(server);

        Ok(config_res)
    }

    pub(crate) async fn stop_proxy_server(&mut self) -> Result<bool, String> {
        tokio::task::block_in_place(|| self.proxy_environment.restore()).map_err(|e| e.to_string())?;
        let Some(mut server) = self.proxy_server.take() else {
            return Ok(false);
        };
        server
            .shutdown()
            .await
            .inspect_err(|err| error!("{}", err.chain()))
            .map_err(|err| err.to_string())?;
        Ok(true)
    }

    pub(crate) fn pac_server_status(&self) -> ExecutionStatus {
        self.proxy_pac_server
            .as_ref()
            .map(ProxyPacServer::proxy_status)
            .unwrap_or(ExecutionStatus::Fail)
    }

    pub(crate) async fn start_pac_server(&mut self, config: PacServerCommand) -> Result<(), String> {
        self.stop_pac_server().await?;
        let server = ProxyPacServer::new(config)
            .await
            .inspect_err(|err| error!("{}", err.chain()))
            .map_err(|err| err.to_string())?;
        if self.preferences.enabled(ParameterId::ForceSystemToUseExposedProxyPac) {
            let result = tokio::task::block_in_place(|| self.system_pac.apply(server.address));
            if let Err(err) = result {
                let mut server = server;
                server.shutdown().await.map_err(|stop| format!("{err}; {stop}"))?;
                return Err(err.to_string());
            }
        }
        self.proxy_pac_server = Some(server);

        Ok(())
    }

    pub(crate) async fn stop_pac_server(&mut self) -> Result<bool, String> {
        tokio::task::block_in_place(|| self.system_pac.restore()).map_err(|e| e.to_string())?;
        let Some(mut server) = self.proxy_pac_server.take() else {
            return Ok(false);
        };
        server
            .shutdown()
            .await
            .inspect_err(|err| error!("{}", err.chain()))
            .map_err(|err| err.to_string())?;
        Ok(true)
    }

    pub(crate) fn restore_system_settings(&mut self) {
        if let Err(err) = self.system_pac.restore() {
            error!("Cannot restore system PAC: {err}");
        }
        if let Err(err) = self.proxy_environment.restore() {
            error!("Cannot restore proxy environment: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::ProxyModeCommand;

    #[tokio::test(flavor = "multi_thread")]
    async fn restart_reuses_listener_port_and_stop_reports_idle() {
        let mut state = AppState::new(Preferences::default());
        let direct = |port| ProxyServerCommand {
            host: "127.0.0.1".into(),
            port,
            proxy_mode: ProxyModeCommand::Direct,
        };
        assert!(!state.stop_proxy_server().await.unwrap());
        let bound = state.start_proxy_server(direct(0)).await.unwrap();
        let restarted = state.start_proxy_server(direct(bound.port)).await.unwrap();
        assert_eq!(restarted.port, bound.port);
        assert!(matches!(state.proxy_server_status(), ExecutionStatus::Success));
        assert!(state.stop_proxy_server().await.unwrap());
        assert!(matches!(state.proxy_server_status(), ExecutionStatus::Fail));
    }
}
