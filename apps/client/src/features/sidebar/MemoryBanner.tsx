// A warning above 85% of a daemon's memory limit (#2383, FR-013, FR-014): a daemon with no
// cgroup figures (no snapshot) shows nothing and no error. Plain React Native, one code path.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { MemorySnapshot } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";

/** The share of the limit in use above which the banner shows (strictly greater). */
export const MEMORY_WARNING_PERCENT = 85;

export const memoryWarns = (memory: MemorySnapshot | null | undefined): memory is MemorySnapshot =>
  memory != null && memory.percent_used > MEMORY_WARNING_PERCENT;

export function MemoryBanner({ daemonName, memory }: { daemonName: string; memory: MemorySnapshot | null | undefined }) {
  const t = useT();
  const theme = useTheme();
  if (!memoryWarns(memory)) return null;
  return (
    <View
      testID="memory-banner"
      accessible
      accessibilityRole="alert"
      accessibilityLiveRegion="polite"
      style={{ padding: spacing.sm, backgroundColor: theme.colors.errorContainer }}
    >
      <Text variant="bodySmall" style={{ color: theme.colors.onErrorContainer }}>
        {t("sidebar.memoryWarning", { daemon: daemonName, percent: memory.percent_used, limit: memory.limit_mib })}
      </Text>
    </View>
  );
}
