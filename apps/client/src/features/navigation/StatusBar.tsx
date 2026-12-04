// The status bar at the foot of the home screen (#2061 T090): the orchestrator connection, the
// daemons online, the sessions, and how many need the user.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { PlanUsageStatus } from "./PlanUsageStatus";

export function StatusBar() {
  const t = useT();
  const theme = useTheme();
  const connected = useSnapshot((s) => s.connection.kind === "connected");
  const snapshot = useSnapshot((s) => s.snapshot);
  const daemons = snapshot?.daemons ?? [];
  const sessions = snapshot?.sessions ?? [];
  // The plan usage of each online daemon, only while connected: a stale reading would look current.
  const online = connected && snapshot ? daemons.filter((d) => d.status === "online") : [];
  // Connected but no snapshot yet, there is nothing to count. Not connected, the counts would be the last snapshot's: say only that (FR-013 marks it stale).
  const parts = !connected
    ? [t("status.disconnected")]
    : !snapshot
    ? [t("status.connected")]
    : [
        t("status.connected"),
        t("status.daemons", { online: daemons.filter((d) => d.status === "online").length, total: daemons.length }),
        t("status.sessions", { count: sessions.length }),
        t("status.attention", { count: sessions.filter((s) => s.attention).length }),
      ];
  return (
    <View
      testID="status-bar"
      role="contentinfo"
      accessibilityLabel={t("status.label")}
      style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.md, paddingHorizontal: spacing.lg, paddingVertical: spacing.xs, backgroundColor: theme.colors.surfaceVariant }}
    >
      {parts.map((p, i) => (
        <Text key={i} testID={`status-bar-${i}`} variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {p}
        </Text>
      ))}
      {online.map((d) => (
        <PlanUsageStatus key={d.id} daemon={d} showDaemon={online.length > 1} />
      ))}
    </View>
  );
}
