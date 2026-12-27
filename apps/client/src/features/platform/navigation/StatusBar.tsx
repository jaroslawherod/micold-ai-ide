// The status bar at the foot of the home screen (#2061 T090): the orchestrator connection, the
// daemons online, the sessions, and how many need the user. "Need you: N" (2174 FR-002, FR-003) counts
// the Overview's needs-you group and opens its first session, as the board orders it at press time.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import type { AppTheme } from "../../../theme/buildTheme";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton } from "../../../ui/AppButton";
import { AppText } from "../../../ui/AppText";
import { needsYouQuestions } from "../../coordination/child";
import { triage } from "../overview/triage";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { PlanUsageStatus } from "./PlanUsageStatus";

export interface StatusBarProps {
  /** The session open in view: it never needs the user. */
  open?: SessionId;
  onOpenSession?: (id: SessionId) => void;
}

export function StatusBar({ open, onOpenSession }: StatusBarProps = {}) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  const connected = useSnapshot((s) => s.connection.kind === "connected");
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const daemons = snapshot?.daemons ?? [];
  const sessions = snapshot?.sessions ?? [];
  // The plan usage of each online daemon, only while connected: a stale reading would look current.
  const online =
    connected && snapshot ? daemons.filter((d) => d.status === "online") : [];
  // Connected but no snapshot yet, there is nothing to count. Not connected, the counts would be the last snapshot's: say only that (FR-013 marks it stale).
  const parts = !connected
    ? [t("status.disconnected")]
    : !snapshot
      ? [t("status.connected")]
      : [
          t("status.connected"),
          t("status.daemons", {
            online: daemons.filter((d) => d.status === "online").length,
            total: daemons.length,
          }),
          t("status.sessions", { count: sessions.length }),
        ];
  const needYou =
    connected && snapshot
      ? triage(snapshot, connection, open).needsYou
      : undefined;
  // #2778 M4 (US9): the coordinators' questions waiting for the user.
  const questions = connected ? needsYouQuestions(snapshot).length : 0;
  return (
    <View
      testID="status-bar"
      role="contentinfo"
      accessibilityLabel={t("status.label")}
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: spacing.md,
        paddingHorizontal: spacing.lg,
        paddingVertical: spacing.xs,
        backgroundColor: theme.extraColors.surfaceContainer,
        borderTopWidth: 1,
        borderTopColor: theme.colors.outlineVariant,
      }}
    >
      {parts.map((p, i) => (
        <AppText key={i} testID={`status-bar-${i}`} role="caption" tone="muted">
          {p}
        </AppText>
      ))}
      {needYou ? (
        // The slim bar keeps its height: the button's touch target overlaps the bar's padding.
        <View style={{ marginVertical: -spacing.xs }}>
          <AppButton
            testID="need-you-jump"
            label={t("status.attention", { count: needYou.length })}
            compact
            disabled={needYou.length === 0}
            onPress={() => needYou[0] && onOpenSession?.(needYou[0].id)}
            accessibilityLabel={t("status.attentionJump", { count: needYou.length })}
          />
        </View>
      ) : null}
      {questions > 0 ? (
        <AppText testID="status-bar-questions" role="caption" tone="muted">
          {t("status.questions", { count: questions })}
        </AppText>
      ) : null}
      {online.map((d) => (
        <PlanUsageStatus key={d.id} daemon={d} showDaemon={online.length > 1} />
      ))}
    </View>
  );
}
