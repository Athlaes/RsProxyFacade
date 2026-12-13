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

  pasteUrl(event: ClipboardEvent) {
    let value = event.clipboardData?.getData("text/plain");
    value = value?.trim();
    if (value?.startsWith("https://")) {
      value = value.replace("https://", "");
    }
    if (value?.startsWith("http://")) {
      value = value.replace("http://", "");
    }
    if (!value || !new RegExp(/^.*[:][0-9]{1,5}$/).exec(value)) {
      return;
    }

    const [host, port] = value.split(":");
    this.hostControl().setValue(host);
    this.portControl().setValue(Number(port));

    event.preventDefault();
    event.stopPropagation();
  }

  copyToClipBoard() {
    globalThis.navigator.clipboard
      .writeText(`http://${this.hostControl().getRawValue()}:${String(this.portControl().getRawValue())}`)
      .then(() => {
        this.snackService.open("Url copied", "Close", { duration: 4000, panelClass: ["app-snackbar"] });
      })
      .catch(() => {
        this.snackService.open("Couldn't copy url", "Close", { duration: 4000, panelClass: ["app-snackbar", "fail"] });
      });
  }
}
