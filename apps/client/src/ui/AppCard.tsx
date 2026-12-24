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
  padding?: "sm" | "md" | "lg";
  children: ReactNode;
  testID?: string;
}

const LEVEL_2 = elevation.levels[2].shadow;

export function AppCard({ tone = "surface", padding = "md", children, testID }: AppCardProps) {
  const theme = useTheme<AppTheme>();
  const fill = { surface: theme.extraColors.surfaceContainerLow, raised: theme.extraColors.surfaceContainer, outlined: theme.colors.surface }[tone];
  const shadow = theme.dark ? LEVEL_2.alpha.dark : LEVEL_2.alpha.light;
  return (
    <View
      testID={testID}
      style={[
        { backgroundColor: fill, borderColor: theme.colors.outlineVariant, borderWidth: 1, borderRadius: shape.medium, padding: spacing[padding] },
        tone === "raised"
          ? { shadowColor: theme.colors.shadow, shadowOffset: { width: 0, height: LEVEL_2.offsetY }, shadowRadius: LEVEL_2.blur, shadowOpacity: shadow }
          : null,
      ]}
    >
      {children}
    </View>
  );
}
