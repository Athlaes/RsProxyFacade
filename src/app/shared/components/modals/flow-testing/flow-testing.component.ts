import { Component, effect, inject, signal } from "@angular/core";
import { FormBuilder, FormControl, FormGroup, ReactiveFormsModule } from "@angular/forms";
import { MatDialogModule, MatDialogRef } from "@angular/material/dialog";
import { requiredValidator } from "../../../config/validators";
import { MatFormFieldModule } from "@angular/material/form-field";
import { MatButtonModule } from "@angular/material/button";
import { MatInputModule } from "@angular/material/input";
import { CommandService } from "../../../services/command.service";
import { MatSnackBar } from "@angular/material/snack-bar";
import { toSignal } from "@angular/core/rxjs-interop";
import { debounceTime } from "rxjs";

interface FlowTestingFormData {
  url: FormControl<string>;
}

@Component({
  imports: [MatDialogModule, MatFormFieldModule, ReactiveFormsModule, MatButtonModule, MatInputModule],
  selector: "app-flow-testing",
  styleUrl: "./flow-testing.component.scss",
  templateUrl: "./flow-testing.component.html",
})
export class FlowTestingComponent {
  private readonly dialogRef = inject(MatDialogRef);
  private readonly formBuilder = inject(FormBuilder);
  private readonly commandService = inject(CommandService);
  private readonly snackService = inject(MatSnackBar);
  readonly testing = signal(false);

  flowTestingForm: FormGroup<FlowTestingFormData> = this.formBuilder.nonNullable.group({
    url: this.formBuilder.nonNullable.control(localStorage.getItem("tested-url") ?? "", {
      validators: [requiredValidator],
    }),
  });

  valueChange = toSignal(this.flowTestingForm.valueChanges.pipe(debounceTime(500)));

  private readonly saveInLocalStorage = effect(() => {
    const changed = this.valueChange();
    if (changed?.url) {
      localStorage.setItem("tested-url", changed.url);
    }
  });

  close() {
    this.dialogRef.close();
  }

  async testConnection(): Promise<void> {
    if (this.flowTestingForm.invalid || this.testing()) return;
    this.testing.set(true);
    try {
      const result = await this.commandService.testConnection(this.flowTestingForm.controls.url.value);
      this.snackService.open(
        `Connection test returned HTTP ${String(result.status)} from ${result.stage}`,
        "Close",
        {
          panelClass: result.status >= 400 ? ["app-snackbar", "fail"] : ["app-snackbar"],
          duration: 4000,
        },
      );
    } catch (error) {
      this.snackService.open(typeof error === "string" ? error : "Connection test failed.", "Close", {
        panelClass: ["app-snackbar", "fail"],
        duration: 4000,
      });
    } finally {
      this.testing.set(false);
    }
  }
}
