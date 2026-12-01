// The sidebar (FR-010, FR-011, FR-013): every daemon's projects, worktrees and sessions, grouped
// by daemon and project in the orchestrator's order. An offline daemon stays listed, marked stale.
import React, { useCallback, useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import { assertNever, type DaemonStatus, type RowKey, type SessionId } from "@micold/protocol";
import { LocationRow } from "../../components/LocationRow";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useNow } from "../../platform/useNow";
import { NewSessionDialog } from "../session/NewSessionDialog";
import { AttentionList } from "../attention/AttentionList";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "./SnapshotProvider";
import { isStale, sidebarTree, type DaemonGroup } from "./store";

const STATUS_GLYPH: Record<DaemonStatus, string> = { online: "●", offline: "○", "needs-update": "▲" };

export function statusLabel(status: DaemonStatus): MessageId {
  switch (status) {
    case "online":
      return "daemon.status.online";
    case "offline":
      return "daemon.status.offline";
    case "needs-update":
      return "daemon.status.needsUpdate";
    default:
      return assertNever(status);
  }
}

/** A centred message for the loading, failed and empty states. */
export function Notice({ id, alert = false }: { id: MessageId; alert?: boolean }) {
  const t = useT();
  return (
    <View accessible accessibilityRole={alert ? "alert" : "text"} style={{ padding: spacing.md }}>
      <Text variant="bodyMedium">{t(id)}</Text>
    </View>
  );
}

function DaemonSection({
  group,
  selected,
  onSelect,
  onOpenSession,
}: {
  group: DaemonGroup;
  selected?: RowKey;
  onSelect: (k: RowKey) => void;
  onOpenSession?: (id: SessionId) => void;
}) {
  const { t, formatSince } = useTranslator();
  const theme = useTheme();
  const connection = useSnapshot((s) => s.connection);
  const updatedAt = useSnapshot((s) => s.updatedAt);
  const now = useNow();
  const stale = isStale(group.daemon.status, connection);
  return (
    <View style={{ gap: spacing.xs }}>
      <View testID="daemon-header" accessibilityRole="header" style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text variant="titleSmall" numberOfLines={1} style={{ flex: 1, minWidth: 0 }}>
          {group.daemon.name}
        </Text>
        <Text variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant, flexShrink: 0 }}>
          {STATUS_GLYPH[group.daemon.status]} {t(statusLabel(group.daemon.status))}
        </Text>
      </View>
      {stale && updatedAt !== null ? (
        <Text testID="stale-note" variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {t("sidebar.stale", { when: formatSince(updatedAt, Math.max(now, updatedAt)) })}
        </Text>
      ) : null}
      {group.projects.length === 0 ? <Notice id="sidebar.noProjects" /> : null}
      {group.projects.map((project) => (
        <View key={project.key} style={{ gap: spacing.xs }}>
          <Text testID="project-header" variant="labelLarge" numberOfLines={1} style={{ color: theme.colors.onSurfaceVariant }}>
            {project.project.name}
          </Text>
          {project.locations.map((row) => (
            <LocationRow key={row.key} row={row} stale={stale} selected={row.key === selected} onSelect={onSelect} onOpenSession={onOpenSession} />
          ))}
        </View>
      ))}
    </View>
  );
}

export function Sidebar({ onOpenSession, open }: { onOpenSession?: (id: SessionId) => void; open?: SessionId } = {}) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const failed = useSnapshot((s) => s.failed);
  const [selected, setSelectedState] = useState<RowKey | undefined>(undefined);
  const setSelected = useCallback((key: RowKey) => setSelectedState(key), []);
  const [creating, setCreating] = useState(false);
  const created = useCallback(
    (id: SessionId) => {
      setCreating(false);
      onOpenSession?.(id);
    },
    [onOpenSession],
  );
  let body: React.ReactNode;
  if (failed) body = <Notice id="sidebar.loadFailed" alert />;
  else if (!snapshot) body = <Notice id="sidebar.loading" />;
  else if (snapshot.daemons.length === 0) body = <Notice id="sidebar.empty" />;
  else
    body = sidebarTree(snapshot).map((group) => (
      <DaemonSection key={group.key} group={group} selected={selected} onSelect={setSelected} onOpenSession={onOpenSession} />
    ));
  return (
    <View testID="sidebar" accessibilityLabel={t("sidebar.label")} role="navigation" style={{ gap: spacing.md, padding: spacing.md }}>
      {snapshot ? (
        <Button mode="contained-tonal" onPress={() => setCreating(true)} accessibilityLabel={t("session.new.action")} style={{ alignSelf: "flex-start" }}>
          {t("session.new.action")}
        </Button>
      ) : null}
      <AttentionList open={open} onOpenSession={onOpenSession} />
      {creating ? <NewSessionDialog visible onDismiss={() => setCreating(false)} onCreated={created} /> : null}
      {body}
    </View>
  );
}
