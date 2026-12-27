// The tree's level badge (#2381 M5.1, mockup layout-1): D daemon, P project, W worktree, so the levels
// differ by more than colour and indent. Hidden from assistive technology: the row's label and
// `aria-level` already say what it is.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui/AppText";

export type Level = "daemon" | "project" | "worktree";

/** The badge's side, in px (the mockup's 3.6 units). */
export const LEVEL_BADGE_SIZE = 18;

export function LevelBadge({ level }: { level: Level }) {
  const t = useT();
  const { colors } = useTheme();
  const look = {
    daemon: { backgroundColor: colors.onSurface },
    project: { backgroundColor: colors.primary },
    worktree: { borderWidth: 1, borderColor: colors.onSurfaceVariant },
  }[level];
  return (
    <View
      testID={`level-badge-${level}`}
      aria-hidden
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      style={[{ width: LEVEL_BADGE_SIZE, height: LEVEL_BADGE_SIZE, marginEnd: spacing.xs, borderRadius: shape.small, alignItems: "center", justifyContent: "center", flexShrink: 0 }, look]}
    >
      <AppText role="caption" tone={level === "worktree" ? "muted" : "onAccent"}>
        {t(`sidebar.badge.${level}`)}
      </AppText>
    </View>
  );
}
