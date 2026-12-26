// The desk's drawer (#2989 FR-004, FR-005, FR-012): "New coordinator", the coordinators with their state,
// unfinished workers and what needs the user, and at its end "All sessions" and the status (#3030). The rail
// has the same as destinations and a mark, the phone's modal drawer as it is here.
import React from "react";
import { View } from "react-native";
import { Badge, useTheme } from "react-native-paper";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppListRow, AppText, StateMark } from "../../../ui";
import { IconAction } from "../../../ui/IconAction";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import { triage } from "../../platform/overview/triage";
import type { ShellDrawer } from "../../platform/shell/AppShell";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { needsYouCounts } from "../child";
import { coordinatorMark } from "../coordinatorCauseKey";
import { unfinishedWorkers } from "./derive";
import { DeskStatus, DeskStatusMark, useDeskStatus } from "./DeskStatus";

export interface CoordinatorDrawerInput extends Pick<ShellDrawer, "modalOpen" | "onModalOpen" | "onModalClose" | "maxWidth"> {
  selected: string | undefined;
  onPick(id: string): void;
  onNew(): void;
  onAllSessions(): void;
}

export function useCoordinatorDrawer({ selected, onPick, onNew, onAllSessions, ...modal }: CoordinatorDrawerInput): ShellDrawer {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const status = useDeskStatus();
  const coordinators = snapshot?.coordinators ?? [];
  // The Overview's waiting group.
  const waiting = snapshot ? triage(snapshot, connection, undefined).counts["needs-you"] : 0;
  const counts = needsYouCounts(snapshot);
  const badge = (id: string) => {
    const count = counts.get(id);
    return count ? { count, label: t("needsYou.badge", { count }) } : undefined;
  };
  return {
    ...modal,
    view: `desk:${selected ?? ""}`,
    fab: null,
    railFab: (
      <WhenMayChange>
        <IconAction icon="plus" label={t("coordinator.new.action")} onPress={onNew} testID="new-coordinator-action" />
      </WhenMayChange>
    ),
    destinations: [
      ...coordinators.map((c) => ({ id: c.id, icon: "account-tie-outline", label: c.name, selected: c.id === selected, badge: badge(c.id), onPress: () => onPick(c.id) })),
      { id: "all-sessions", icon: "view-dashboard-outline", label: t("desk.allSessions.title"), ...(waiting > 0 ? { badge: { count: waiting, label: t("desk.allSessions.waiting", { count: waiting }) } } : {}), onPress: onAllSessions },
    ],
    header: (
      <WhenMayChange>
        <AppButton emphasis="tonal" icon="plus" label={t("coordinator.new.action")} onPress={onNew} testID="new-coordinator-action" />
      </WhenMayChange>
    ),
    body: (
      <View testID="coordinator-list" role="region" accessibilityLabel={t("coordinator.section.title")}>
        {snapshot && coordinators.length === 0 ? (
          <View style={{ padding: spacing.sm }}>
            <AppText tone="muted">{t("coordinator.empty")}</AppText>
          </View>
        ) : null}
        {coordinators.map((c) => (
          <Row key={c.id} coordinator={c} workers={unfinishedWorkers(snapshot, c.id)} badge={badge(c.id)} selected={c.id === selected} onPress={() => onPick(c.id)} />
        ))}
      </View>
    ),
    railFoot: <DeskStatusMark status={status} />,
    // The selected coordinator's own items are in the desk's header (FR-012).
    waits: waiting > 0 || [...counts.keys()].some((id) => id !== selected),
    footer: (
      <View style={{ gap: spacing.sm }}>
        <AllSessions sessions={snapshot?.sessions.length} waiting={waiting} onPress={onAllSessions} />
        <Line />
        <DeskStatus status={status} />
      </View>
    ),
  };
}

function Row({ coordinator: c, workers, badge, selected, onPress }: { coordinator: CoordinatorView; workers: number; badge?: { count: number; label: string }; selected: boolean; onPress(): void }) {
  const t = useT();
  const mark = coordinatorMark(c.runtime.state);
  const words = { name: c.name, state: t(mark.label), workers: t("desk.workers", { count: workers }) };
  return (
    <AppListRow
      testID={`coordinator-row-${c.name}`}
      title={c.name}
      tooltip={c.name}
      accessibilityLabel={badge ? t("desk.rowNeeds", { ...words, needs: badge.label }) : t("desk.row", words)}
      selected={selected}
      onPress={onPress}
      meta={
        <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", columnGap: spacing.sm }}>
          <StateMark {...mark} label={words.state} textTestID={`coordinator-row-state-${c.name}`} />
          <AppText role="caption" tone="muted">
            {words.workers}
          </AppText>
        </View>
      }
      trailing={badge ? <Badge testID={`coordinator-row-badge-${c.name}`}>{badge.count}</Badge> : null}
    />
  );
}

/** Sets the status apart from "All sessions". */
function Line() {
  const { colors } = useTheme();
  return <View style={{ borderTopWidth: 1, borderColor: colors.outlineVariant }} />;
}

/** The way to every session (FR-012): how many there are, and how many the Overview's waiting group shows. */
function AllSessions({ sessions, waiting, onPress }: { sessions: number | undefined; waiting: number; onPress(): void }) {
  const t = useT();
  const counts = sessions !== undefined ? [t("desk.allSessions.count", { count: sessions }), ...(waiting > 0 ? [t("desk.allSessions.waiting", { count: waiting })] : [])].join(" · ") : undefined;
  const title = t("desk.allSessions.title");
  return <AppListRow testID="all-sessions-entry" title={title} subtitle={counts} accessibilityLabel={counts ? `${title}, ${counts}` : title} onPress={onPress} />;
}
