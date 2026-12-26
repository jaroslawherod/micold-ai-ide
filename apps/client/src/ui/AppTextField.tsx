// The kit's one text field (#2381 M3, R-INPUT-1): outlined, `shape.small`, `bodyMedium`, label inside,
// the error as text under the field in the `error` role (R-COLOR-4: never colour alone).
import React from "react";
import { View, type TextInputProps } from "react-native";
import { HelperText, TextInput, useTheme } from "react-native-paper";
import { monoFamily, sansFamily } from "../platform/fonts";
import { shape, typeScale } from "../theme/tokens.generated";

export interface AppTextFieldProps {
  label: string;
  /** The field's accessible name when its label repeats (a row of a list); the label otherwise. */
  accessibilityLabel?: string;
  value: string;
  onChangeText(value: string): void;
  error?: string;
  helper?: string;
  secure?: boolean;
  /** The browser neither fills the field nor suggests or checks its text: a secret that goes one way. */
  noAutofill?: boolean;
  multiline?: boolean;
  mono?: boolean;
  disabled?: boolean;
  /** Shown in the empty field in place of the floating label; `label` then only names the field. */
  placeholder?: string;
  /** An icon button at the field's end, such as a clear button. */
  trailing?: { icon: string; label: string; onPress(): void };
  /** The lower field, for a toolbar or the sidebar. */
  dense?: boolean;
  testID?: string;
  /** The text under the field; `<testID>-note` unless given. */
  noteTestID?: string;
  numberOfLines?: number;
  autoCapitalize?: TextInputProps["autoCapitalize"];
  autoCorrect?: boolean;
  keyboardType?: TextInputProps["keyboardType"];
  autoFocus?: boolean;
  onKeyPress?: TextInputProps["onKeyPress"];
  onSubmitEditing?: TextInputProps["onSubmitEditing"];
}

const NO_AUTOFILL = { autoComplete: "off", textContentType: "none", importantForAutofill: "no", spellCheck: false } as const;

export function AppTextField({ label, accessibilityLabel = label, value, onChangeText, error, helper, secure, noAutofill = false, multiline, mono, disabled, placeholder, trailing, dense, testID, noteTestID, numberOfLines, autoCapitalize, autoCorrect, keyboardType, autoFocus, onKeyPress, onSubmitEditing }: AppTextFieldProps) {
  const { colors } = useTheme();
  const note = error ?? helper;
  return (
    <View>
      <TextInput
        mode="outlined"
        label={placeholder ? undefined : label}
        placeholder={placeholder}
        dense={dense}
        right={trailing ? <TextInput.Icon icon={trailing.icon} accessibilityLabel={trailing.label} onPress={trailing.onPress} /> : undefined}
        value={value}
        onChangeText={onChangeText}
        error={!!error}
        secureTextEntry={secure}
        multiline={multiline}
        disabled={disabled}
        testID={testID}
        numberOfLines={numberOfLines}
        autoCapitalize={autoCapitalize}
        autoCorrect={autoCorrect}
        keyboardType={keyboardType}
        autoFocus={autoFocus}
        onKeyPress={onKeyPress}
        onSubmitEditing={onSubmitEditing}
        accessibilityLabel={accessibilityLabel}
        {...(noAutofill ? NO_AUTOFILL : {})}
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
        <HelperText type={error ? "error" : "info"} visible accessibilityRole={error ? "alert" : undefined} testID={noteTestID ?? (testID ? `${testID}-note` : undefined)}>
          {note}
        </HelperText>
      ) : null}
    </View>
  );
}
