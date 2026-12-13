import { Component, effect, inject, signal } from "@angular/core";
import { toSignal } from "@angular/core/rxjs-interop";
import { FormBuilder, FormControl, FormGroup, FormsModule, ReactiveFormsModule, Validators } from "@angular/forms";
import { MatSnackBar } from "@angular/material/snack-bar";
import { debounceTime } from "rxjs";
import { CommandService } from "../../shared/services/command.service";
import { MatExpansionModule } from "@angular/material/expansion";
import { MatFormFieldModule } from "@angular/material/form-field";
import { ExpansionPanelComponent } from "../../shared/components/design-system/expansion-panel/expansion-panel.component";
import { MatTabChangeEvent, MatTabsModule } from "@angular/material/tabs";
import { ServerStatusComponent } from "../../shared/components/common/server-status/server-status.component";
import { MatIconModule } from "@angular/material/icon";
import { ProxyServerConfig, ProxyMode } from "../../shared/models/commands";
import { MatButtonModule } from "@angular/material/button";
import { MatInputModule } from "@angular/material/input";
import { PanelSectionComponent } from "../../shared/components/design-system/expansion-panel/panel-section/panel-section.component";
import { BadgeStatus } from "../../shared/components/design-system/badge/badge.component";
import { MatSlideToggleModule } from "@angular/material/slide-toggle";
import { ServerService } from "../../shared/services/server.service";
import { integerValidator, requiredValidator } from "../../shared/config/validators";
import { StatusIndicatorComponent } from "../../shared/components/design-system/status-indicator/status-indicator.component";
import { HostPortInputComponent } from "../../shared/components/design-system/host-port-input/host-port-input.component";
import { PacUrlInputComponent } from "../../shared/components/design-system/pac-url-input/pac-url-input.component";

type ProxyModeOptions = "Direct" | "System" | "Manual" | "Pac";

interface CreateProxyForm {
  host: FormControl<string>;
  port: FormControl<number>;
  proxyMode: FormControl<ProxyModeOptions>;
  proxyHost: FormControl<string>;
  proxyPort: FormControl<number>;
  proxyBypass: FormControl<string>;
  proxyPacUrl: FormControl<string>;
  useExposedPacServer: FormControl<boolean>;
}

@Component({
  imports: [
    MatExpansionModule,
    MatFormFieldModule,
    MatInputModule,
    ReactiveFormsModule,
    FormsModule,
    ExpansionPanelComponent,
    MatTabsModule,
    ServerStatusComponent,
    PanelSectionComponent,
    MatIconModule,
    MatButtonModule,
    MatSlideToggleModule,
    StatusIndicatorComponent,
    HostPortInputComponent,
    PacUrlInputComponent
],
  selector: "app-proxy-server",
  styleUrl: "./proxy-server.component.scss",
  templateUrl: "./proxy-server.component.html",
})
export class ProxyServerComponent {
  private readonly snackService = inject(MatSnackBar);
  protected readonly serverService = inject(ServerService);
  protected readonly commandService = inject(CommandService);
  proxyModeTabs: ProxyModeOptions[] = ["Direct", "System", "Manual", "Pac"];
  expanded = signal<boolean>(localStorage.getItem("proxy-server-expanded") === "true");

  createProxyForm: FormGroup<CreateProxyForm> = new FormBuilder().group({
    host: new FormControl(localStorage.getItem("server_form_host") ?? "localhost", {
      nonNullable: true,
      validators: [requiredValidator],
    }),
    port: new FormControl(Number(localStorage.getItem("server_form_port") ?? "3128"), {
      nonNullable: true,
      validators: [Validators.max(65535), Validators.min(1), requiredValidator, integerValidator],
    }),
    proxyMode: new FormControl<ProxyModeOptions>(
      (localStorage.getItem("server_form_proxy_mode") as ProxyModeOptions | null) ?? "Direct",
      {
        nonNullable: true,
        validators: [requiredValidator],
      },
    ),
    proxyHost: new FormControl(localStorage.getItem("server_form_proxy_host") ?? "", {
      nonNullable: true,
      validators: [],
    }),
    proxyPort: new FormControl(Number(localStorage.getItem("server_form_proxy_port") ?? "8080"), {
      nonNullable: true,
      validators: [Validators.max(65535), Validators.min(1), integerValidator],
    }),
    proxyBypass: new FormControl(localStorage.getItem("server_form_proxy_bypass") ?? "", {
      nonNullable: true,
      validators: [],
    }),
    proxyPacUrl: new FormControl(localStorage.getItem("server_form_proxy_pac_url") ?? "", {
      nonNullable: true,
      validators: [],
    }),
    useExposedPacServer: new FormControl(localStorage.getItem("server_form_proxy_use_exposed_pac_server") === "true", {
      nonNullable: true,
      validators: [],
    }),
  });
  private readonly createProxyFormChange = toSignal(this.createProxyForm.valueChanges.pipe(debounceTime(500)));
  private readonly exposedPacUrlChange = toSignal(this.createProxyForm.controls.useExposedPacServer.valueChanges);

  private readonly forcePacUrlWhenExposedIsTrue = effect(() => {
    const exposedPacUrl = this.exposedPacUrlChange();
    if (exposedPacUrl) {
      this.syncExposedPacUrl();
    } else {
      this.createProxyForm.controls.proxyPacUrl.enable();
    }
  });

  private disableFormWhenStarted = effect(() => {
    if (this.serverService.isProxyServerStarted()) {
      this.createProxyForm.disable();
    } else {
      this.createProxyForm.enable();
    }
  });

  private readonly syncWithLocalStorage = effect(() => {
    if (!this.createProxyFormChange()) return;
    const proxyForm = this.createProxyForm.getRawValue();
    localStorage.setItem("server_form_host", proxyForm.host);
    localStorage.setItem("server_form_port", String((proxyForm.port as number | null) ?? 3128));
    localStorage.setItem("server_form_proxy_host", proxyForm.proxyHost);
    localStorage.setItem("server_form_proxy_port", String((proxyForm.proxyPort as number | null) ?? 1));
    localStorage.setItem("server_form_proxy_bypass", proxyForm.proxyBypass);
    localStorage.setItem("server_form_proxy_pac_url", proxyForm.proxyPacUrl);
    localStorage.setItem("server_form_proxy_use_exposed_pac_server", String(proxyForm.useExposedPacServer));
  });

  private readonly saveExpansionStatus = effect(() => {
    localStorage.setItem("proxy-server-expanded", String(this.expanded()));
  });

  usesExposedPac(): boolean {
    const { proxyMode, useExposedPacServer } = this.createProxyForm.controls;
    return proxyMode.value === "Pac" && useExposedPacServer.value;
  }

  private syncExposedPacUrl(): void {
    const host = localStorage.getItem("server_pac_form_host") ?? "localhost";
    const port = localStorage.getItem("server_pac_form_port") ?? "3129";
    const address = host.includes(":") && !host.startsWith("[") ? `[${host}]` : host;
    this.createProxyForm.controls.proxyPacUrl.disable();
    this.createProxyForm.controls.proxyPacUrl.setValue(`http://${address}:${port}/proxy.pac`);
  }

  updateStatus(status: BadgeStatus) {
    switch (status) {
      case "success":
        this.serverService.isProxyServerStarted.set(true);
        break;
      default:
        this.serverService.isProxyServerStarted.set(false);
    }
  }

  updateProxyModeControl(tabEvent: MatTabChangeEvent) {
    const controls = this.createProxyForm.controls;
    controls.proxyMode.setValue(this.proxyModeTabs[tabEvent.index]);
    switch (this.proxyModeTabs[tabEvent.index]) {
      case "Direct":
      case "System":
        controls.proxyPacUrl.removeValidators([requiredValidator]);
        controls.proxyHost.removeValidators([requiredValidator]);
        controls.proxyPort.removeValidators([requiredValidator]);
        break;
      case "Pac":
        controls.proxyPacUrl.addValidators([requiredValidator]);
        controls.proxyHost.removeValidators([requiredValidator]);
        controls.proxyPort.removeValidators([requiredValidator]);
        break;
      case "Manual":
        controls.proxyPacUrl.removeValidators([requiredValidator]);
        controls.proxyHost.addValidators([requiredValidator]);
        controls.proxyPort.addValidators([requiredValidator]);
    }
    for (const control of [controls.proxyHost, controls.proxyPort, controls.proxyPacUrl]) {
      control.updateValueAndValidity({ emitEvent: false });
    }
    localStorage.setItem("server_form_proxy_mode", this.proxyModeTabs[tabEvent.index]);
  }

  startProxyServer() {
    this.createProxyForm.markAllAsTouched();
    if (this.usesExposedPac()) {
      this.syncExposedPacUrl();
    }
    if (!this.createProxyForm.valid) {
      this.snackService.open("Invalid form, fix to continue", "Close", {
        panelClass: ["app-snackbar", "fail"],
        duration: 4000,
      });
      return;
    }
    if (this.usesExposedPac() && !this.serverService.isProxyPacServerStarted()) {
      this.snackService.open("Server is configured to use exposed pac file but server is not started", "Close", {
        panelClass: ["app-snackbar", "fail"],
        duration: 4000,
      });
      return;
    }

    const proxyConfig = this.toProxyConfig(this.createProxyForm);
    void this.serverService.startProxyServer(proxyConfig);
  }

  getInitialTabIndex() {
    const index = this.proxyModeTabs.indexOf(
      (localStorage.getItem("server_form_proxy_mode") as ProxyModeOptions | null) ?? "Direct",
    );
    this.updateProxyModeControl({ index } as MatTabChangeEvent);
    return index;
  }

  private toProxyConfig(createProxyForm: FormGroup<CreateProxyForm>): ProxyServerConfig {
    return {
      host: createProxyForm.controls.host.getRawValue(),
      port: createProxyForm.controls.port.getRawValue(),
      proxyMode: this.toProxyMode(createProxyForm),
    };
  }

  private toProxyMode(createProxyForm: FormGroup<CreateProxyForm>): ProxyMode {
    switch (createProxyForm.controls.proxyMode.getRawValue()) {
      case "Direct":
        return "direct";
      case "System":
        return "system";
      case "Manual":
        return {
          manual: {
            host: createProxyForm.controls.proxyHost.getRawValue(),
            port: createProxyForm.controls.proxyPort.getRawValue(),
            bypass: createProxyForm.controls.proxyBypass.getRawValue(),
          },
        };
      case "Pac":
        return {
          pac: { url: createProxyForm.controls.proxyPacUrl.getRawValue() },
        };
    }
  }
}
