// The kit's one text field (#2381 M3, R-INPUT-1): outlined, `shape.small`, `bodyMedium`, label inside,
// the error as text under the field in the `error` role (R-COLOR-4: never colour alone). `bare` is the same
// field inside a surface that already draws the edge, such as the composer's box (#2381 M5.4).
import React from "react";
import { View, type TextInputProps } from "react-native";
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
  testID?: string;
  autoFocus?: boolean;
  onKeyPress?: TextInputProps["onKeyPress"];
  onSubmitEditing?: TextInputProps["onSubmitEditing"];
  /** No outline, fill or floating label: the surface around it shows the edge and the focus. `label` stays the accessible name. */
  bare?: boolean;
  placeholder?: string;
  numberOfLines?: number;
  /** Where to put the caret; absent leaves it to the field. */
  selection?: TextInputProps["selection"];
  onSelectionChange?: TextInputProps["onSelectionChange"];
  onFocus?: TextInputProps["onFocus"];
  onBlur?: TextInputProps["onBlur"];
}

export function AppTextField({ label, value, onChangeText, error, helper, secure, multiline, mono, disabled, testID, autoFocus, onKeyPress, onSubmitEditing, bare = false, placeholder, numberOfLines, selection, onSelectionChange, onFocus, onBlur }: AppTextFieldProps) {
  const { colors } = useTheme();
  const note = error ?? helper;
  return (
    <View>
      <TextInput
        {...(bare ? { mode: "flat" as const, dense: true, underlineStyle: { height: 0 } } : { mode: "outlined" as const, label })}
        value={value}
        onChangeText={onChangeText}
        error={!!error}
        secureTextEntry={secure}
        multiline={multiline}
        disabled={disabled}
        testID={testID}
        placeholder={placeholder}
        numberOfLines={numberOfLines}
        {...(selection ? { selection } : {})}
        onSelectionChange={onSelectionChange}
        onFocus={onFocus}
        onBlur={onBlur}
        autoFocus={autoFocus}
        onKeyPress={onKeyPress}
        onSubmitEditing={onSubmitEditing}
        accessibilityLabel={label}
        outlineStyle={{ borderRadius: shape.small }}
        outlineColor={colors.outline}
        activeOutlineColor={colors.primary}
        style={{ backgroundColor: bare ? "transparent" : colors.surface }}
        contentStyle={{
          fontFamily: mono ? monoFamily : sansFamily,
          fontSize: typeScale.bodyMedium.size,
          lineHeight: typeScale.bodyMedium.lineHeight,
          ...(bare ? { paddingHorizontal: 0 } : {}),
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
