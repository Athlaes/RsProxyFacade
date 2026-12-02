import { inject, Service, signal } from "@angular/core";
import { CommandService, parseError } from "./command.service";
import { MatSnackBar } from "@angular/material/snack-bar";
import { ProxyPacServerConfig, ProxyServerConfig } from "../models/commands";

@Service()
export class ServerService {
  private readonly commandService = inject(CommandService);
  private readonly snackService = inject(MatSnackBar);

  isProxyPacServerStarted = signal(false);
  isProxyServerStarted = signal(false);

  startProxyPacServer(config: ProxyPacServerConfig) {
    return this.commandService
      .startProxyPacServer(config)
      .then(() => {
        this.isProxyPacServerStarted.set(true);
        this.snackService.open("Proxy pac server started successfully", "Close", {
          panelClass: ["app-snackbar"],
          duration: 4000,
        });
        return true;
      })
      .catch((err: unknown) => {
        this.snackService.open(parseError(err), "Close", {
          panelClass: ["app-snackbar", "fail"],
          duration: 4000,
        });
        return false;
      });
  }

  stopProxyPacServer() {
    this.commandService
      .stopProxyPacServer()
      .then(() => {
        this.isProxyPacServerStarted.set(false);
        this.snackService.open("Proxy pac server stopped successfully", "Close", {
          panelClass: ["app-snackbar"],
          duration: 4000,
        });
      })
      .catch((err: unknown) => {
        this.snackService.open(parseError(err), "Close", {
          panelClass: ["app-snackbar", "fail"],
          duration: 4000,
        });
      });
  }

  startProxyServer(config: ProxyServerConfig) {
    return this.commandService
      .startProxyServer(config)
      .then(() => {
        this.isProxyServerStarted.set(true);
        this.snackService.open("Proxy server started successfully", "Close", {
          panelClass: ["app-snackbar"],
          duration: 4000,
        });
      })
      .catch((err: unknown) =>
        this.snackService.open(parseError(err), "Close", {
          panelClass: ["app-snackbar", "fail"],
          duration: 4000,
        }),
      );
  }

  stopProxyServer() {
    this.commandService
      .stopProxyServer()
      .then(() => {
        this.isProxyServerStarted.set(false);
        this.snackService.open("Proxy server stopped successfully", "Close", {
          panelClass: ["app-snackbar"],
          duration: 4000,
        });
      })
      .catch((err: unknown) => {
        this.snackService.open(parseError(err), "Close", {
          panelClass: ["app-snackbar", "fail"],
          duration: 4000,
        });
      });
  }
}
