import { Component, inject, input } from "@angular/core";
import { FormControl, ReactiveFormsModule } from "@angular/forms";
import { MatButtonModule } from "@angular/material/button";
import { MatFormFieldModule } from "@angular/material/form-field";
import { MatIconModule } from "@angular/material/icon";
import { MatInputModule } from "@angular/material/input";
import { MatSnackBar } from "@angular/material/snack-bar";
import { MatTooltipModule } from "@angular/material/tooltip";

@Component({
  imports: [MatFormFieldModule, ReactiveFormsModule, MatInputModule, MatButtonModule, MatIconModule, MatTooltipModule],
  selector: "app-host-port-input",
  styleUrl: "./host-port-input.component.scss",
  templateUrl: "./host-port-input.component.html",
})
export class HostPortInputComponent {
  private readonly snackService = inject(MatSnackBar);
  hostControl = input.required<FormControl<string>>();
  portControl = input.required<FormControl<number>>();
  hostPlaceholder = input<string>("");
  copyUrlSuffix = input<string>("");

  pasteUrl(event: ClipboardEvent) {
    const value = event.clipboardData?.getData("text/plain").trim() ?? "";
    const match = /^(?:https?:\/\/)?(\[[^\]]+\]|[^:/?#@\s[\]]+):(\d{1,5})$/i.exec(value);
    if (!match) {
      return;
    }

    const [, host, port] = match;
    this.hostControl().setValue(host.startsWith("[") ? host.slice(1, -1) : host);
    this.portControl().setValue(Number(port));

    event.preventDefault();
    event.stopPropagation();
  }

  copyToClipBoard() {
    const host = this.hostControl().getRawValue();
    const urlHost = host.includes(":") && !host.startsWith("[") ? `[${host}]` : host;
    globalThis.navigator.clipboard
      .writeText(`http://${urlHost}:${String(this.portControl().getRawValue())}${this.copyUrlSuffix()}`)
      .then(() => {
        this.snackService.open("Url copied", "Close", { duration: 4000, panelClass: ["app-snackbar"] });
      })
      .catch(() => {
        this.snackService.open("Couldn't copy url", "Close", { duration: 4000, panelClass: ["app-snackbar", "fail"] });
      });
  }
}
