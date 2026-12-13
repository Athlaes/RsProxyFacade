import { Component, input } from "@angular/core";
import { BadgeStatus } from "../badge/badge.component";

@Component({
  imports: [],
  selector: "app-status-indicator",
  styleUrl: "./status-indicator.component.scss",
  templateUrl: "./status-indicator.component.html",
})
export class StatusIndicatorComponent {
  class = input<BadgeStatus>("fail");
}
