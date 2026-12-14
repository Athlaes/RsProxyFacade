import { Component, inject, OnInit, ViewChild } from "@angular/core";
import { MatSnackBar } from "@angular/material/snack-bar";
import { CommandService, parseError } from "../shared/services/command.service";
import { MatExpansionModule } from "@angular/material/expansion";
import { ProxyServerComponent } from "./proxy-server/proxy-server.component";
import { PacServerComponent } from "./pac-server/pac-server.component";

@Component({
  imports: [MatExpansionModule, ProxyServerComponent, PacServerComponent],
  selector: "app-home",
  styleUrl: "./home.component.scss",
  templateUrl: "./home.component.html",
})
export class HomeComponent implements OnInit {
  @ViewChild(ProxyServerComponent, { static: true }) private proxy!: ProxyServerComponent;
  @ViewChild(PacServerComponent, { static: true }) private pac!: PacServerComponent;
  private readonly commands = inject(CommandService);
  private readonly snackbar = inject(MatSnackBar);

  ngOnInit(): void {
    void this.startConfiguredServers();
  }

  private async startConfiguredServers(): Promise<void> {
    try {
      const preferences = await this.commands.getPreferences();
      const enabled = preferences.categories.flatMap((c) => c.parameters).filter((p) => p.value === true);
      const startProxy =
        enabled.some((p) => p.id === "startProxyServerOnAppStart") &&
        (await this.commands.getProxyServerStatus()) !== "success";
      const needsPac = startProxy && this.proxy.usesExposedPac();
      if (needsPac || enabled.some((p) => p.id === "startPacServerOnAppStart")) {
        if ((await this.commands.getPacServerStatus()) === "success") {
          this.pac.updateStatus("success");
        } else if (!(await this.pac.startProxyPacServer()) && needsPac) {
          return;
        }
      }
      if (startProxy) this.proxy.startProxyServer();
    } catch (err) {
      this.snackbar.open(parseError(err), "Close", { duration: 4000 });
    }
  }
}
