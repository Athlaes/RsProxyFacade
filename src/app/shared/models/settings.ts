export type ParameterValue = string | string[] | boolean | { key: string; value: string }[];

export type ParameterName =
  | "startProxyServerOnAppStart"
  | "startPacServerOnAppStart"
  | "startAppOnOsStart"
  | "MinimizeToTray"
  | "setSystemHttpEnvVarToRsProxyFacade"
  | "forceSystemToUseExposedProxyPac";

export interface Preferences {
  categories: Category[];
}

export interface Category {
  id: string;
  label: string;
  parameters: Parameter[];
}

export interface Parameter {
  type: "bool" | "array";
  label: string;
  id: ParameterName;
  value: ParameterValue;
}
