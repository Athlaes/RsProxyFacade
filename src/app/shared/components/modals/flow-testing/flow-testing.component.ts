import { Component, inject } from "@angular/core";
import { FormBuilder, FormControl, FormGroup, ReactiveFormsModule } from "@angular/forms";
import { MatDialogModule, MatDialogRef } from "@angular/material/dialog";
import { requiredValidator } from "../../../config/validators";
import { MatFormFieldModule } from "@angular/material/form-field";
import { MatButtonModule } from "@angular/material/button";
import { MatInputModule } from "@angular/material/input";
import { CommandService } from "../../../services/command.service";
import { MatSnackBar } from "@angular/material/snack-bar";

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

  flowTestingForm: FormGroup<FlowTestingFormData> = this.formBuilder.nonNullable.group({
    url: this.formBuilder.nonNullable.control(localStorage.getItem("tested-url") ?? "", {
      validators: [requiredValidator],
    }),
  });

  close() {
    this.dialogRef.close();
  }

  testConnection() {
    if (this.flowTestingForm.invalid) return;
    const formResult = this.flowTestingForm.getRawValue();
    this.commandService
      .testConnection(formResult.url)
      .then(() => {
        this.snackService.open("Connection was successfull", "Close", {
          panelClass: ["app-snackbar", "fail"],
          duration: 4000,
        });
      })
      .catch((err: unknown) => {
        console.error(err);
        this.snackService.open("An error occured during testing", "Close", {
          panelClass: ["app-snackbar", "fail"],
          duration: 4000,
        });
      });
  }
}
