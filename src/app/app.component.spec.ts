import { TestBed } from "@angular/core/testing";
import { MatDialog } from "@angular/material/dialog";
import { vi } from "vitest";
import { AppComponent } from "./app.component";
import { FlowTestingComponent } from "./shared/components/modals/flow-testing/flow-testing.component";
import { SettingsComponent } from "./shared/components/modals/settings/settings.component";

describe("Application toolbar", () => {
  const open = vi.fn();
  beforeEach(() => {
    localStorage.removeItem("themeMode");
    TestBed.configureTestingModule({ providers: [{ provide: MatDialog, useValue: { open } }] });
  });
  afterEach(() => {
    localStorage.removeItem("themeMode");
    document.body.style.colorScheme = "";
  });

  it("restores the saved theme and keeps the icon, application and stored choice in sync", () => {
    localStorage.setItem("themeMode", "dark");
    const app = TestBed.createComponent(AppComponent).componentInstance;
    expect(app.lightModeIcon()).toBe("light_mode_filled");
    for (const [theme, scheme, icon] of [
      ["auto", "light dark", "light_mode_auto"],
      ["light", "light", "light_mode"],
      ["dark", "dark", "light_mode_filled"],
    ]) {
      app.nextTheme();
      TestBed.tick();
      expect(localStorage.getItem("themeMode")).toBe(theme);
      expect(document.body.style.colorScheme).toBe(scheme);
      expect(app.lightModeIcon()).toBe(icon);
    }
  });

  it("opens the preferences dialog", () => {
    TestBed.createComponent(AppComponent).componentInstance.openSettings();
    expect(open).toHaveBeenCalledWith(SettingsComponent, expect.anything());
  });

  it("opens the connection tester", () => {
    TestBed.createComponent(AppComponent).componentInstance.openFlowTestingDialog();
    expect(open).toHaveBeenCalledWith(FlowTestingComponent, expect.anything());
  });
});
