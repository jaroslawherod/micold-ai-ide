// A worktree's parallel-count badge (#1956 FR-007, contracts/ui-contract.md *Badge*): the number of its
// sessions running in parallel, shown from `PARALLEL_MIN`, as a button that opens its Runs screen. It is
// its own button, never inside another, so pressing it opens Runs and nothing under it.
import React from "react";
import { Pressable } from "react-native";
import { useTheme } from "react-native-paper";
import { AppText } from "../../../ui/AppText";
import { PARALLEL_MIN } from "./runs";
import { useT } from "../../../i18n/IntlProvider";
import { useFocusRing } from "../../../platform/focusRing";
import { shape, spacing } from "../../../theme/tokens.generated";

export interface RunCountBadgeProps {
  count: number;
  onPress(): void;
  /** False: out of the tab order (a tree row's button, reached with Shift+F10). */
  tabbable?: boolean;
  testID?: string;
}

/** The badge's height, in px: a pill that fits a card header's corner and a tree row. */
const SIZE = 24;

export function RunCountBadge({ count, onPress, tabbable = true, testID }: RunCountBadgeProps) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  if (count < PARALLEL_MIN) return null;
  return (
    <Pressable
      testID={testID}
      accessibilityRole="button"
      accessibilityLabel={t("runs.badge.open", { count })}
      {...(tabbable ? { focusable: true } : { focusable: false, tabIndex: -1 })}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      onPress={onPress}
      style={[
        { minWidth: SIZE, height: SIZE, paddingHorizontal: spacing.xs, borderRadius: shape.full, alignItems: "center", justifyContent: "center", backgroundColor: theme.colors.primary },
        ring.style,
      ]}
    >
      <AppText role="caption" tone="onAccent">
        {t("runs.badge.count", { count })}
      </AppText>
    </Pressable>
  );
}
