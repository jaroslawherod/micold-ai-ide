// The kit's one text field (#2381 M3, R-INPUT-1): outlined, `shape.small`, `bodyMedium`, label inside,
// the error as text under the field in the `error` role (R-COLOR-4: never colour alone).
import React from "react";
import { View } from "react-native";
import { HelperText, TextInput, useTheme } from "react-native-paper";
import { monoFamily, sansFamily } from "../platform/fonts";
import { shape, typeScale } from "../theme/tokens.generated";

export interface AppTextFieldProps {
  label: string;
  value: string;
  onChangeText(value: string): void;
  error?: string;
  helper?: string;
  secure?: boolean;
  multiline?: boolean;
  mono?: boolean;
  disabled?: boolean;
  /** For a field that opens on the user's own press. */
  autoFocus?: boolean;
  testID?: string;
}

export function AppTextField({ label, value, onChangeText, error, helper, secure, multiline, mono, disabled, autoFocus, testID }: AppTextFieldProps) {
  const { colors } = useTheme();
  const note = error ?? helper;
  return (
    <View>
      <TextInput
        mode="outlined"
        label={label}
        value={value}
        onChangeText={onChangeText}
        error={!!error}
        secureTextEntry={secure}
        multiline={multiline}
        disabled={disabled}
        autoFocus={autoFocus}
        testID={testID}
        accessibilityLabel={label}
        outlineStyle={{ borderRadius: shape.small }}
        outlineColor={colors.outline}
        activeOutlineColor={colors.primary}
        style={{ backgroundColor: colors.surface }}
        contentStyle={{
          fontFamily: mono ? monoFamily : sansFamily,
          fontSize: typeScale.bodyMedium.size,
          lineHeight: typeScale.bodyMedium.lineHeight,
        }}
      />
      {note ? (
        <HelperText type={error ? "error" : "info"} visible testID={testID ? `${testID}-note` : undefined}>
          {note}
        </HelperText>
      ) : null}
    </View>
  );
}
