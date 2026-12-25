// The kit's list row (#2381 M3, R-LIST-1, R-DENS-1/2): at least 30 px, a `bodyMedium` title with an
// optional `bodySmall` second line, `primaryContainer` when selected. `level` is the tree depth: an
// indent and a guide line, both outside the text so truncation never moves them (R-DENS-2).
import React, { type ReactNode } from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import { spacing, state } from "../theme/tokens.generated";
import { AppText } from "./AppText";

export const LIST_ROW_MIN_HEIGHT = 30;

export interface AppListRowProps {
  title: string;
  subtitle?: string;
  leading?: ReactNode;
  trailing?: ReactNode;
  /** Tree depth: 0 is flush; each level indents by `spacing.md` and draws a guide line. */
  level?: 0 | 1 | 2 | 3;
  selected?: boolean;
  onPress?(): void;
  truncate?: "end" | "middle";
  testID?: string;
}

export function AppListRow({ title, subtitle, leading, trailing, level = 0, selected = false, onPress, truncate = "end", testID }: AppListRowProps) {
  const { colors } = useTheme();
  const body = (hovered: boolean, pressed: boolean) => (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        minHeight: LIST_ROW_MIN_HEIGHT,
        gap: spacing.sm,
        paddingVertical: spacing.xs,
        paddingEnd: spacing.sm,
        paddingStart: spacing.sm + level * spacing.md,
        backgroundColor: selected ? colors.primaryContainer : pressed ? stateLayer(colors.onSurface, state.opacity.pressed) : hovered ? stateLayer(colors.onSurface, state.opacity.hover) : "transparent",
      }}
    >
      {level > 0 ? <View testID={testID ? `${testID}-guide` : undefined} style={{ position: "absolute", start: spacing.sm + (level - 1) * spacing.md + spacing.xs, top: 0, bottom: 0, width: 1, backgroundColor: colors.outlineVariant }} /> : null}
      {leading}
      <View style={{ flex: 1, minWidth: 0 }}>
        <AppText numberOfLines={1} ellipsizeMode={truncate === "middle" ? "middle" : "tail"} role="body">
          {title}
        </AppText>
        {subtitle ? (
          <AppText role="caption" tone="muted" numberOfLines={1}>
            {subtitle}
          </AppText>
        ) : null}
      </View>
      {trailing}
    </View>
  );
  if (!onPress) return <View testID={testID} accessibilityState={{ selected }}>{body(false, false)}</View>;
  return (
    <Pressable testID={testID} onPress={onPress} accessibilityRole="button" accessibilityLabel={title} accessibilityState={{ selected }}>
      {({ hovered, pressed }: { hovered?: boolean; pressed: boolean }) => body(!!hovered, pressed)}
    </Pressable>
  );
}

export function stateLayer(hex: string, alpha: number): string {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${alpha})`;
}
