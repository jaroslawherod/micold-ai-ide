// The kit's list row (#2381 M3, R-LIST-1, R-DENS-1/2): at least 30 px, a `bodyMedium` title with an
// optional `bodySmall` second line, `primaryContainer` when selected. `level` is the tree depth: an
// indent and a guide line, both outside the text so truncation never moves them (R-DENS-2).
import React, { type ReactNode } from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import { spacing, state } from "../theme/tokens.generated";
import { AppText } from "./AppText";
import { Tooltip } from "./Tooltip";

export const LIST_ROW_MIN_HEIGHT = 30;

export interface AppListRowProps {
  title: string;
  subtitle?: string;
  /** The second line in place of `subtitle`: marks with their words. */
  meta?: ReactNode;
  /** The row's full name for screen readers, when its marks belong to it; the title otherwise. */
  accessibilityLabel?: string;
  /** Shown beside the row on hover and focus: the full text of a title that may be cut. */
  tooltip?: string;
  leading?: ReactNode;
  trailing?: ReactNode;
  /** Tree depth: 0 is flush; each level indents by `spacing.md` and draws a guide line. */
  level?: 0 | 1 | 2 | 3;
  selected?: boolean;
  onPress?(): void;
  truncate?: "end" | "middle";
  testID?: string;
}

export function AppListRow({ title, subtitle, meta, accessibilityLabel, tooltip, leading, trailing, level = 0, selected = false, onPress, truncate = "end", testID }: AppListRowProps) {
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
        {meta}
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
  const row = (
    <Pressable testID={testID} onPress={onPress} accessibilityRole="button" accessibilityLabel={accessibilityLabel ?? title} accessibilityState={{ selected }}>
      {({ hovered, pressed }: { hovered?: boolean; pressed: boolean }) => body(!!hovered, pressed)}
    </Pressable>
  );
  return tooltip ? <Tooltip title={tooltip}>{row}</Tooltip> : row;
}

export function stateLayer(hex: string, alpha: number): string {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${alpha})`;
}

/** A filled control's own fill under the pointer (#3049): the state layer of its ink laid over it,
 * opaque, as the control has only one background to give. Both colours are `#rrggbb`. */
export function hoverFill(fill: string, ink: string): string {
  const [under, over] = [fill, ink].map((hex) => parseInt(hex.slice(1), 16));
  const mix = (shift: number) => Math.round(((under! >> shift) & 255) * (1 - state.opacity.hover) + ((over! >> shift) & 255) * state.opacity.hover);
  return `rgb(${mix(16)}, ${mix(8)}, ${mix(0)})`;
}
