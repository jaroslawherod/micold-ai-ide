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
  /** Its text can be read, selected and scrolled, not changed. */
  readOnly?: boolean;
  /** The field's largest height, in px: a longer text scrolls in it. */
  maxHeight?: number;
  /** A fixed height, in px, for a long text that is read in the field. */
  height?: number;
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
  /** Enter submits and the keyboard stays: for a field that is saved and then read or changed again. */
  keepFocusOnSubmit?: boolean;
  /** No outline, fill or floating label: the surface around it shows the edge and the focus. `label` stays the accessible name. */
  bare?: boolean;
  /** Where to put the caret; absent leaves it to the field. */
  selection?: TextInputProps["selection"];
  onSelectionChange?: TextInputProps["onSelectionChange"];
  onFocus?: TextInputProps["onFocus"];
  onBlur?: TextInputProps["onBlur"];
  /** The field itself, for what gives it the focus. */
  fieldRef?: React.RefObject<{ focus(): void } | null> | undefined;
}

const NO_AUTOFILL = { autoComplete: "off", textContentType: "none", importantForAutofill: "no", spellCheck: false } as const;

export function AppTextField({ label, accessibilityLabel = label, value, onChangeText, error, helper, secure, noAutofill = false, multiline, mono, disabled, readOnly, maxHeight, height, placeholder, trailing, dense, testID, noteTestID, numberOfLines, autoCapitalize, autoCorrect, keyboardType, autoFocus, onKeyPress, onSubmitEditing, keepFocusOnSubmit, bare = false, selection, onSelectionChange, onFocus, onBlur, fieldRef }: AppTextFieldProps) {
  const { colors } = useTheme();
  const note = error ?? helper;
  return (
    <View>
      <TextInput
        {...(fieldRef ? { ref: fieldRef as never } : {})}
        {...(bare ? { mode: "flat" as const, dense: true, underlineStyle: { height: 0 } } : { mode: "outlined" as const, label: placeholder ? undefined : label, dense })}
        placeholder={placeholder}
        right={trailing ? <TextInput.Icon icon={trailing.icon} accessibilityLabel={trailing.label} onPress={trailing.onPress} /> : undefined}
        value={value}
        onChangeText={onChangeText}
        error={!!error}
        secureTextEntry={secure}
        multiline={multiline}
        disabled={disabled}
        {...(readOnly ? { editable: false } : {})}
        testID={testID}
        numberOfLines={numberOfLines}
        autoCapitalize={autoCapitalize}
        autoCorrect={autoCorrect}
        keyboardType={keyboardType}
        {...(selection ? { selection } : {})}
        onSelectionChange={onSelectionChange}
        // A browser scrolls only the caret of a focused textarea into view, which can leave the rest below the window.
        onFocus={(e) => {
          if (multiline) (e?.target as unknown as { scrollIntoView?(o: object): void } | undefined)?.scrollIntoView?.({ block: "nearest" });
          onFocus?.(e);
        }}
        onBlur={onBlur}
        autoFocus={autoFocus}
        onKeyPress={onKeyPress}
        onSubmitEditing={onSubmitEditing}
        {...(keepFocusOnSubmit ? { blurOnSubmit: false } : {})}
        accessibilityLabel={accessibilityLabel}
        {...(noAutofill ? NO_AUTOFILL : {})}
        outlineStyle={{ borderRadius: shape.small }}
        outlineColor={colors.outline}
        activeOutlineColor={colors.primary}
        style={{ backgroundColor: bare ? "transparent" : colors.surface, ...(maxHeight === undefined ? {} : { maxHeight }), ...(height === undefined ? {} : { height }) }}
        contentStyle={{
          fontFamily: mono ? monoFamily : sansFamily,
          fontSize: typeScale.bodyMedium.size,
          lineHeight: typeScale.bodyMedium.lineHeight,
          ...(bare ? { paddingHorizontal: 0 } : {}),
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
