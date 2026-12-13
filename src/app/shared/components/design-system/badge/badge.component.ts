import { Component, input } from "@angular/core";
import { StatusIndicatorComponent } from "../status-indicator/status-indicator.component";

export type BadgeStatus = "warning" | "success" | "fail";

@Component({
  imports: [StatusIndicatorComponent],
  selector: "app-badge",
  styleUrl: "./badge.component.scss",
  templateUrl: "./badge.component.html",
})
export class BadgeComponent {
  connexionStatus = input.required<BadgeStatus>();
}
