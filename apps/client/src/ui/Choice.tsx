// One option of a dialog (#2061): a radio of a single choice (the default), or a yes/no checkbox.
import React from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { spacing } from "../theme/tokens.generated";

const ROW = { flexDirection: "row", gap: spacing.sm, paddingVertical: spacing.xs } as const;
const GLYPHS = { radio: ["◉", "○"], checkbox: ["☑", "☐"] } as const;

export interface KeyEvent {
  key?: string;
  nativeEvent?: { key?: string };
  preventDefault?(): void;
}

/** react-native-web presses a button with Space, but not a radio or a checkbox. */
export function pressOnSpace(e: KeyEvent, disabled: boolean, press: () => void) {
  if (disabled || (e.key ?? e.nativeEvent?.key) !== " ") return;
  e.preventDefault?.();
  press();
}

function Label({ label, detail }: { label: string; detail?: string }) {
  if (!detail) return <Text variant="bodyMedium">{label}</Text>;
  return (
    <View style={{ flexShrink: 1 }}>
      <Text variant="bodyMedium">{label}</Text>
      <Text variant="bodySmall">{detail}</Text>
    </View>
  );
}

/** A row among the choices that cannot be chosen: it has no box, and its words are in line with theirs. */
export function NoChoice({ label, detail, testID }: { label: string; detail?: string; testID?: string }) {
  return (
    <View testID={testID} style={ROW}>
      {/* The room of the box, in whatever width the font gives it. */}
      <Text aria-hidden style={{ opacity: 0 }}>
        {GLYPHS.checkbox[1]}
      </Text>
      <Label label={label} detail={detail} />
    </View>
  );
}

export function Choice({ label, detail, checked, onPress, role = "radio", disabled = false, testID }: { label: string; /** A quieter second line. */ detail?: string; testID?: string; checked: boolean; onPress(): void; role?: "radio" | "checkbox"; disabled?: boolean }) {
  const theme = useTheme();
  return (
    <Pressable
      testID={testID}
      accessibilityRole={role}
      accessibilityLabel={detail ? `${label}. ${detail}` : label}
      accessibilityState={{ checked, disabled }}
      // react-native-web drops `accessibilityState` here, so the browser (and its tests) saw no state (#2205).
      aria-checked={checked}
      disabled={disabled}
      onPress={onPress}
      {...({ onKeyDown: (e: KeyEvent) => pressOnSpace(e, disabled, onPress) } as object)}
      style={{ ...ROW, opacity: disabled ? 0.5 : 1 }}
    >
      <Text style={{ color: theme.colors.primary }}>{GLYPHS[role][checked ? 0 : 1]}</Text>
      <Label label={label} detail={detail} />
    </Pressable>
  );
}
