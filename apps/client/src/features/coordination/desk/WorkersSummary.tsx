// The phone's and the compact desk's workers in one row (#2989 FR-018): how many are not finished, and of
// them those that wait for the user, are ready and work. A press opens the list. No worker, no row.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { useIsRtl } from "../../../platform/direction";
import { AppIcon } from "../../../ui/AppIcon";
import { AppListRow } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { workersSummary } from "./derive";

export function WorkersSummary({ coordinator, onOpen }: { coordinator: string; onOpen(): void }) {
  const t = useT();
  const { colors } = useTheme();
  const rtl = useIsRtl();
  const { any, total, waiting, ready, working } = workersSummary(
    useSnapshot((s) => s.snapshot),
    coordinator,
  );
  if (!any) return null;
  const title = t("desk.workers", { count: total });
  const parts = [
    ...(waiting ? [t("desk.summary.waiting", { count: waiting })] : []),
    ...(ready ? [t("desk.summary.ready", { count: ready })] : []),
    ...(working ? [t("desk.summary.working", { count: working })] : []),
  ];
  return (
    <View style={{ paddingHorizontal: spacing.sm }}>
      <AppListRow testID="desk-workers-summary" title={title} subtitle={parts.join(" · ")} accessibilityLabel={[title, ...parts].join(", ")} trailing={<AppIcon name={rtl ? "chevron-left" : "chevron-right"} size={20} color={colors.onSurfaceVariant} />} onPress={onOpen} />
    </View>
  );
}
