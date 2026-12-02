import { ValidatorFn, Validators } from "@angular/forms";

// Angular Material detects required fields by comparing the validator function itself.
// eslint-disable-next-line @typescript-eslint/unbound-method -- Angular exposes this static method as a standalone ValidatorFn.
export const requiredValidator: ValidatorFn = Validators.required;

export const integerValidator: ValidatorFn = (control) => {
  if (control.value === null || control.value === "") {
    return null;
  }

  return Number.isInteger(control.value) ? null : { integer: true };
};
