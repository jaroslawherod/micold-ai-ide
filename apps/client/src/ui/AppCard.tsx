// The kit's surface (#2381 M3, R-CARD-1, R-ELEV-1): flat, `shape.medium`, a 1 px `outlineVariant`
// border and no shadow. Cards do not nest (rules doc). `raised` is for things that float (a menu,
// R-ELEV-2, level 2): `surfaceContainer` fill and the level 2 shadow.
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { elevation, shape, spacing } from "../theme/tokens.generated";

export type CardTone = "surface" | "raised" | "outlined";
export interface AppCardProps {
  tone?: CardTone;
  /** `none` for a card whose parts run edge to edge: it clips them to its corners. */
  padding?: "none" | "sm" | "md" | "lg";
  /** The space between its children. */
  gap?: "xs" | "sm" | "md";
  /** A failed item, or one that waits for the user (a thicker start edge): the edge takes the status colour. The card says the state in words too. */
  status?: "error" | "warning";
  /** Names the card as one group for assistive technology. */
  label?: string;
  /** It gives way when its column is short: a part of it scrolls. */
  shrink?: boolean;
  children: ReactNode;
  testID?: string;
}

const ATTENTION_EDGE = 4;
const LEVEL_2 = elevation.levels[2].shadow;

export function AppCard({ tone = "surface", padding = "md", gap, status, label, shrink = false, children, testID }: AppCardProps) {
  const theme = useTheme<AppTheme>();
  const fill = { surface: theme.extraColors.surfaceContainerLow, raised: theme.extraColors.surfaceContainer, outlined: theme.colors.surface }[tone];
  const shadow = theme.dark ? LEVEL_2.alpha.dark : LEVEL_2.alpha.light;
  const edge = status === "error" ? theme.colors.error : status === "warning" ? theme.extraColors.warning : theme.colors.outlineVariant;
  return (
    <View
      testID={testID}
      {...(label === undefined ? {} : { role: "group" as const, accessibilityLabel: label })}
      style={[
        { backgroundColor: fill, borderColor: edge, borderWidth: 1, borderRadius: shape.medium, padding: padding === "none" ? 0 : spacing[padding] },
        gap ? { gap: spacing[gap] } : null,
        shrink ? { flexShrink: 1, minHeight: 0 } : null,
        padding === "none" ? { overflow: "hidden" } : null,
        status === "warning" ? { borderStartWidth: ATTENTION_EDGE } : null,
        tone === "raised"
          ? { shadowColor: theme.colors.shadow, shadowOffset: { width: 0, height: LEVEL_2.offsetY }, shadowRadius: LEVEL_2.blur, shadowOpacity: shadow }
          : null,
      ]}
    >
      {children}
    </View>
  );
}
