// A small set of exclusive choices shown at once (2174 FR-015, FR-016): a radio group of pressable
// options, each focusable and named, the chosen one in the primary-container tone (R-LIST-1, R-CHIP-1). The language and
// the theme in Settings › Appearance use it.
import React from "react";
import { Pressable, StyleSheet, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { shape, spacing } from "../theme/tokens.generated";
import { pressOnSpace, type KeyEvent } from "./Choice";

export interface ChoiceGroupOption<T extends string> {
  value: T;
  label: string;
}

export interface ChoiceGroupProps<T extends string> {
  /** The group's accessible name. */
  label: string;
  value: T;
  options: readonly ChoiceGroupOption<T>[];
  onChange(value: T): void;
  /** Shows the choice and takes none: while it is saved, and for who may only read. */
  disabled?: boolean;
  testID?: string;
  /** Each option's testID is this prefix and its value. */
  optionTestIDPrefix?: string;
}

export function ChoiceGroup<T extends string>({ label, value, options, onChange, disabled = false, testID, optionTestIDPrefix }: ChoiceGroupProps<T>) {
  const theme = useTheme();
  return (
    <View accessible accessibilityRole="radiogroup" accessibilityLabel={label} testID={testID} style={styles.group}>
      {options.map((o) => {
        const checked = o.value === value;
        return (
          <Pressable
            key={o.value}
            accessibilityRole="radio"
            accessibilityLabel={o.label}
            accessibilityState={{ checked, disabled }}
            aria-checked={checked}
            disabled={disabled}
            onPress={() => onChange(o.value)}
            {...({ onKeyDown: (e: KeyEvent) => pressOnSpace(e, disabled, () => onChange(o.value)) } as object)}
            testID={optionTestIDPrefix ? `${optionTestIDPrefix}${o.value}` : undefined}
            style={[
              styles.option,
              {
                backgroundColor: checked ? theme.colors.primaryContainer : "transparent",
                borderColor: theme.colors.outline,
              },
            ]}
          >
            <Text variant="labelLarge" style={{ color: checked ? theme.colors.onPrimaryContainer : disabled ? theme.colors.onSurfaceVariant : theme.colors.onSurface }}>
              {o.label}
            </Text>
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  group: { flexDirection: "row", flexWrap: "wrap", gap: spacing.sm },
  option: {
    borderWidth: 1,
    borderRadius: shape.small,
    paddingVertical: spacing.sm,
    paddingHorizontal: spacing.md,
    minHeight: 40,
    justifyContent: "center",
  },
});
