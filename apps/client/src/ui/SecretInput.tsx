// A field for a secret that goes one way (#2126, FR-002, FR-014): masked, never autofilled or
// suggested by the browser, and cleared by its owner once saved. The value never comes back.
import React from "react";
import { AppTextField } from "./AppTextField";

export function SecretInput({
  label,
  value,
  onChangeText,
  disabled,
  testID,
}: {
  label: string;
  value: string;
  onChangeText(text: string): void;
  disabled?: boolean;
  testID?: string;
}) {
  return (
    <AppTextField label={label} value={value} onChangeText={onChangeText} secure noAutofill autoCapitalize="none" autoCorrect={false} disabled={disabled} testID={testID} />
  );
}
