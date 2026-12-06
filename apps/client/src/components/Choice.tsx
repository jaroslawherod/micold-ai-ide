// One option of a dialog (#2061): a radio of a single choice (the default), or a yes/no checkbox.
import React from "react";
import { Pressable } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { spacing } from "../theme/tokens.generated";

const GLYPHS = { radio: ["◉", "○"], checkbox: ["☑", "☐"] } as const;

export function Choice({ label, checked, onPress, role = "radio", disabled = false }: { label: string; checked: boolean; onPress(): void; role?: "radio" | "checkbox"; disabled?: boolean }) {
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole={role}
      accessibilityLabel={label}
      accessibilityState={{ checked, disabled }}
      // react-native-web drops `accessibilityState` here, so the browser (and its tests) saw no state (#2205).
      aria-checked={checked}
      disabled={disabled}
      onPress={onPress}
      style={{ flexDirection: "row", gap: spacing.sm, paddingVertical: spacing.xs, opacity: disabled ? 0.5 : 1 }}
    >
      <Text style={{ color: theme.colors.primary }}>{GLYPHS[role][checked ? 0 : 1]}</Text>
      <Text variant="bodyMedium">{label}</Text>
    </Pressable>
  );
}
