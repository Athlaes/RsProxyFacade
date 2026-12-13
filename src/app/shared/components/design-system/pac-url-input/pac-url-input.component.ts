import { AfterViewInit, Component, DestroyRef, ElementRef, inject, input, viewChild } from "@angular/core";
import { FormControl, ReactiveFormsModule } from "@angular/forms";
import { MatButtonModule } from "@angular/material/button";
import { MatFormFieldModule } from "@angular/material/form-field";
import { MatIconModule } from "@angular/material/icon";
import { MatInputModule } from "@angular/material/input";
import { MatTooltipModule } from "@angular/material/tooltip";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";

@Component({
  imports: [MatFormFieldModule, ReactiveFormsModule, MatButtonModule, MatIconModule, MatTooltipModule, MatInputModule],
  selector: "app-pac-url-input",
  styleUrl: "./pac-url-input.component.scss",
  templateUrl: "./pac-url-input.component.html",
})
export class PacUrlInputComponent implements AfterViewInit {
  pacUrlControl = input.required<FormControl<string>>();
  pacUrlPlaceholder = input<string>("");
  private readonly dropZone = viewChild.required<ElementRef<HTMLElement>>("dropZone");
  private readonly destroyRef = inject(DestroyRef);

  ngAfterViewInit(): void {
    this.registerDropZone().catch((error: unknown) => {
      console.error("Impossible d’activer la zone de dépôt PAC.", error);
    });
  }

  private async registerDropZone() {
    const unlisten = await getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (this.destroyRef.destroyed || payload.type !== "drop") return;

      const control = this.pacUrlControl();
      if (control.disabled || payload.paths.length !== 1) return;

      // Tauri fournit des pixels physiques, le DOM utilise des pixels CSS.
      const { x, y } = payload.position;
      const target = document.elementFromPoint(x / window.devicePixelRatio, y / window.devicePixelRatio);

      if (!this.dropZone().nativeElement.contains(target)) return;
      if (this.pacUrlControl().disabled) return;

      const [path] = payload.paths;
      if (!path || !/\.(pac|dat)$/i.test(path)) return;

      control.setValue("file://" + path);
      control.markAsDirty();
    });

    if (this.destroyRef.destroyed) {
      unlisten();
    } else {
      this.destroyRef.onDestroy(unlisten);
    }
  }

  async openFile() {
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "PAC Files", extensions: ["pac", "dat"] }],
    });

    if (selected === null || this.pacUrlControl().disabled) return;
    this.pacUrlControl().setValue("file://" + selected);
  }
}
