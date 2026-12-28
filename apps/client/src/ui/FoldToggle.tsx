// A text button that opens or folds a section below it (#2061 T268): the transcript's raw lines and
// subagent runs. It says whether the section is open, for screen readers too; the chevron says it on screen.
import React from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import { spacing } from "../theme/tokens.generated";
import { AppText } from "./AppText";
import { FoldChevron } from "./FoldChevron";

/** A row's height (R-DENS-1). */
const MIN_HEIGHT = 30;

/** `accessibilityLabel` begins with `label` and says more, where several of one name are on a page. */
export function FoldToggle({ open, label, accessibilityLabel = label, onToggle }: { open: boolean; label: string; accessibilityLabel?: string; onToggle(): void }) {
  const { colors } = useTheme();
  return (
    <Pressable accessibilityRole="button" accessibilityState={{ expanded: open }} aria-expanded={open} accessibilityLabel={accessibilityLabel} onPress={onToggle} style={{ alignSelf: "flex-start" }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, minHeight: MIN_HEIGHT }}>
        <FoldChevron open={open} color={colors.primary} />
        <AppText role="labelMedium" tone="accent">
          {label}
        </AppText>
      </View>
    </Pressable>
  );
}
