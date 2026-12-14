import { Service } from "@angular/core";
import { ConnectionTestResult, ProxyPacServerConfig, ProxyServerConfig } from "../models/commands";
import { invoke } from "@tauri-apps/api/core";
import { BadgeStatus } from "../components/design-system/badge/badge.component";
import { Preferences } from "../models/settings";

export const parseError = (err: unknown): string => {
  if (typeof err === "string") return err;
  return "Unknown error occured";
};

@Service()
export class CommandService {
  startProxyServer(proxyConfig: ProxyServerConfig) {
    return invoke<ProxyServerConfig>("start_proxy_server", { config: proxyConfig });
  }

  stopProxyServer() {
    return invoke<string>("stop_proxy_server");
  }

  getProxyServerStatus(): Promise<BadgeStatus> {
    return invoke<BadgeStatus>("proxy_server_status");
  }

  startProxyPacServer(proxyConfig: ProxyPacServerConfig) {
    return invoke<string>("start_proxy_pac_server", { config: proxyConfig });
  }

  stopProxyPacServer() {
    return invoke<string>("stop_proxy_pac_server");
  }

  getPacServerStatus(): Promise<BadgeStatus> {
    return invoke<BadgeStatus>("proxy_pac_server_status");
  }

  getPreferences(): Promise<Preferences> {
    return invoke<Preferences>("get_app_preferences");
  }

  setPreferences(preferences: Preferences): Promise<string> {
    return invoke<string>("save_app_preferences", { preferences });
  }

  testConnection(url: string): Promise<ConnectionTestResult> {
    return invoke<ConnectionTestResult>("test_connection", { url });
  }
}
