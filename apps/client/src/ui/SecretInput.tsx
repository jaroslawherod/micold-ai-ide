// A field for a secret that goes one way (#2126, FR-002, FR-014): masked, never autofilled or
// suggested by the browser, and cleared by its owner once saved. The value never comes back.
import React from "react";
import { TextInput } from "react-native-paper";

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
    <TextInput
      label={label}
      accessibilityLabel={label}
      value={value}
      onChangeText={onChangeText}
      secureTextEntry
      autoComplete="off"
      textContentType="none"
      importantForAutofill="no"
      autoCapitalize="none"
      autoCorrect={false}
      spellCheck={false}
      disabled={disabled}
      testID={testID}
    />
  );
}
