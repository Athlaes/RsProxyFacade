import { Component, inject, OnInit, signal } from "@angular/core";
import { FormBuilder, FormControl, FormGroup, ReactiveFormsModule } from "@angular/forms";
import { MatDialogModule, MatDialogRef } from "@angular/material/dialog";
import { MatButtonModule } from "@angular/material/button";
import { MatFormFieldModule } from "@angular/material/form-field";
import { MatInputModule } from "@angular/material/input";
import { MatSlideToggleModule } from "@angular/material/slide-toggle";
import { CommandService, parseError } from "../../../services/command.service";
import { Category, ParameterName, ParameterValue, Preferences } from "../../../models/settings";
import { MatSnackBar } from "@angular/material/snack-bar";
import { toSignal } from "@angular/core/rxjs-interop";

type PreferencesForm = FormGroup<Record<ParameterName, FormControl<ParameterValue>>>;

@Component({
  imports: [
    MatDialogModule,
    MatButtonModule,
    ReactiveFormsModule,
    MatFormFieldModule,
    MatInputModule,
    MatSlideToggleModule,
  ],
  selector: "app-settings",
  styleUrl: "./settings.component.scss",
  templateUrl: "./settings.component.html",
})
export class SettingsComponent implements OnInit {
  private readonly dialogRef = inject(MatDialogRef);
  private readonly commandService = inject(CommandService);
  private readonly snackService = inject(MatSnackBar);

  protected selectedCategorie = signal<Category | undefined>(undefined);
  protected settings = signal<Preferences | undefined>(undefined);
  protected settingsForm = signal<PreferencesForm | undefined>(undefined);

  constructor() {
    this.commandService
      .getPreferences()
      .then((p) => {
        this.settings.set(p);
        this.selectedCategorie.set(this.settings()?.categories[0]);
      })
      .catch((err) => this.snackService.open(parseError(err), "Close", { panelClass: ["app-snack-bar", "fail"] }));
  }

  async ngOnInit(): Promise<void> {
    try {
      let preferences = await this.commandService.getPreferences();
      this.settings.set(preferences);
      this.selectedCategorie.set(preferences.categories[0]);
      this.settingsForm.set(this.buildForm(preferences));
    } catch (err) {
      console.error(err);
      this.snackService.open(parseError(err), "Close", { panelClass: ["app-snack-bar", "fail"], duration: 2000 });
    }
  }

  private buildForm(preferences: Preferences): PreferencesForm {
    let entries = preferences.categories.flatMap((c) => c.parameters.map((p) => [p.id, p.value] as const));
    const values = Object.fromEntries(entries) as Record<ParameterName, ParameterValue>;
    return new FormBuilder().nonNullable.group<Record<ParameterName, ParameterValue>>(values);
  }

  private formToPreferences(): Preferences {
    const preferences = this.settings();
    const form = this.settingsForm();
    let raw = this.settingsForm()?.getRawValue();

    if (!preferences || !form) {
      throw new Error("Preferences not yet loaded");
    }
    if (!raw) {
      const message = "Couldn't save preferences values";
      this.snackService.open(message, "Close", { panelClass: ["app-snack-bar", "fail"] });
      throw Error(message);
    }

    return {
      ...preferences,
      categories: preferences.categories.map((category) => ({
        ...category,
        parameters: category.parameters.map((p) => ({
          ...p,
          value: raw[p.id],
        })),
      })),
    };
  }

  save() {
    this.commandService
      .setPreferences(this.formToPreferences())
      .then((_) =>
        this.snackService.open("Successfully saved parameter", "Close", {
          panelClass: ["app-snack-bar"],
          duration: 2000,
        }),
      )
      .catch((err) => this.snackService.open(parseError(err), "Close", { panelClass: ["app-snack-bar", "fail"] }));
  }

  close() {
    this.dialogRef.close();
  }
}
