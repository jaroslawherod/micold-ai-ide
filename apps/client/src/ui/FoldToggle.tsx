// A text button that opens or folds a section below it (#2061 T268): the transcript's tool details
// and subagent runs. It says whether the section is open, for screen readers too.
import React from "react";
import { Pressable } from "react-native";
import { Text, useTheme } from "react-native-paper";

export function FoldToggle({ open, label, onToggle }: { open: boolean; label: string; onToggle(): void }) {
  const theme = useTheme();
  return (
    <Pressable accessibilityRole="button" accessibilityState={{ expanded: open }} accessibilityLabel={label} onPress={onToggle}>
      <Text variant="labelSmall" style={{ color: theme.colors.primary }}>
        {label}
      </Text>
    </Pressable>
  );
}
