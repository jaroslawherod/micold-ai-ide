// How large a part of a whole is (#3141), as a bar beside the number that says it: decorative, so
// hidden from a screen reader. `outline` on `surfaceContainer`, no status colour (R-COLOR-1/2/4).
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { shape, spacing } from "../theme/tokens.generated";

export interface ShareBarProps {
  /** Of the whole, 0 to 1; outside it is clamped. */
  share: number;
  /** What the bar is of, for the tooltip of a test. */
  label: string;
  testID?: string;
}

export function ShareBar({ share, label, testID }: ShareBarProps) {
  const { colors, extraColors } = useTheme<AppTheme>();
  const width = `${Math.round(Math.min(1, Math.max(0, share)) * 100)}%` as const;
  return (
    <View
      testID={testID}
      aria-hidden
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      accessibilityLabel={label}
      style={{ alignSelf: "stretch", height: spacing.xs, borderRadius: shape.full, backgroundColor: extraColors.surfaceContainer, overflow: "hidden" }}
    >
      <View testID={testID && `${testID}-fill`} style={{ width, height: spacing.xs, borderRadius: shape.full, backgroundColor: colors.outline }} />
    </View>
  );
}
