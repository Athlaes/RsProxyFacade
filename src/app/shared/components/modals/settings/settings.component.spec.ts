import { TestBed } from "@angular/core/testing";
import { MatDialogRef } from "@angular/material/dialog";
import { MatSnackBar } from "@angular/material/snack-bar";
import { vi } from "vitest";
import { SettingsComponent } from "./settings.component";
import { CommandService } from "../../../services/command.service";

describe("Preferences dialog", () => {
  const commands = { getPreferences: vi.fn(), setPreferences: vi.fn() };
  const open = vi.fn();
  beforeEach(() => {
    vi.resetAllMocks();
    TestBed.configureTestingModule({ providers: [
      { provide: MatDialogRef, useValue: {} },
      { provide: CommandService, useValue: commands },
      { provide: MatSnackBar, useValue: { open } },
    ] });
  });

  it("saves the edited preference and preserves the category and parameter metadata", async () => {
    const parameter = { id: "startProxyServerOnAppStart", type: "bool", label: "Start proxy" };
    const category = { id: "startup", label: "Startup" };
    commands.getPreferences.mockResolvedValue({ categories: [{ ...category, parameters: [{ ...parameter, value: false }] }] });
    commands.setPreferences.mockResolvedValue("ok");
    const fixture = TestBed.createComponent(SettingsComponent);
    await fixture.whenStable();
    (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>('[role="switch"]')?.click();
    (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>("mat-dialog-actions button:last-child")?.click();
    await fixture.whenStable();
    expect(commands.setPreferences).toHaveBeenCalledWith({ categories: [{ ...category, parameters: [{ ...parameter, value: true }] }] });
    expect(open).toHaveBeenCalledWith("Successfully saved parameter", "Close", expect.anything());
  });

  it("displays the backend error and disables saving when loading fails", async () => {
    commands.getPreferences.mockRejectedValue("Preferences unavailable");
    const fixture = TestBed.createComponent(SettingsComponent);
    await fixture.whenStable();
    expect((fixture.nativeElement as HTMLElement).querySelector('[role="alert"]')?.textContent).toContain("Preferences unavailable");
    expect((fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>("mat-dialog-actions button:last-child")?.disabled).toBe(true);
  });
});
