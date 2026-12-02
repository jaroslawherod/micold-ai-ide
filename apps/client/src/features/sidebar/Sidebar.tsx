// The sidebar (FR-010, FR-011, FR-013): every daemon's projects, worktrees and sessions, grouped
// by daemon and project in the orchestrator's order. An offline daemon stays listed, marked stale.
import React, { useCallback, useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import { assertNever, type DaemonStatus, type LocationId, type Project, type RowKey, type SessionId } from "@micold/protocol";
import { LocationRow } from "../../components/LocationRow";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useNow } from "../../platform/useNow";
import { NewSessionDialog } from "../session/NewSessionDialog";
import { AddProjectDialog } from "../projects/AddProjectDialog";
import { ForgetProjectDialog } from "../projects/ForgetProjectDialog";
import { NewWorktreeDialog } from "../projects/NewWorktreeDialog";
import { AttentionList } from "../attention/AttentionList";
import { useReviewStatus } from "../review/useReviewStatus";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "./SnapshotProvider";
import { isStale, sidebarTree, type DaemonGroup, type ProjectGroup } from "./store";

/** The dialog the sidebar shows, if any (#2061 M4b). */
type OpenDialog =
  | { kind: "session"; location?: LocationId }
  | { kind: "add-project" }
  | { kind: "forget-project"; project: Project }
  | { kind: "new-worktree"; project: Project };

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

/** A project's header, actions and worktrees, with their review status (#2061 M4c2). */
function ProjectSection({
  project,
  online,
  stale,
  selected,
  onSelect,
  onOpenSession,
  onDialog,
}: {
  project: ProjectGroup;
  online: boolean;
  stale: boolean;
  selected?: RowKey;
  onSelect: (k: RowKey) => void;
  onOpenSession?: (id: SessionId) => void;
  onDialog?: (dialog: OpenDialog) => void;
}) {
  const t = useT();
  const theme = useTheme();
  const live = online && !stale;
  const review = useReviewStatus(project.project, project.locations.map((l) => l.location.id).join("\n"), live);
  const reading = !live ? undefined : review.kind === "ready" ? review.reading : review.kind === "failed" ? review.reading : undefined;
  return (
    <View style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <Text testID="project-header" variant="labelLarge" numberOfLines={1} style={{ color: theme.colors.onSurfaceVariant, flex: 1, minWidth: 0 }}>
          {project.project.name}
        </Text>
        {onDialog && live ? (
          <>
            <Button compact testID="new-worktree-action" onPress={() => onDialog({ kind: "new-worktree", project: project.project })} accessibilityLabel={t("worktree.new.label", { project: project.project.name })}>
              {t("worktree.new.action")}
            </Button>
            <Button compact testID="forget-project-action" onPress={() => onDialog({ kind: "forget-project", project: project.project })} accessibilityLabel={t("project.forget.label", { name: project.project.name })}>
              {t("project.forget.action")}
            </Button>
          </>
        ) : null}
      </View>
      {reading && !reading.pullRequests ? (
        // Off is not "no pull request": the daemon did not look (pull request status is off by default).
        <Text testID="review-off" variant="labelSmall" accessibilityLabel={t("review.prOffHint")} style={{ color: theme.colors.onSurfaceVariant }}>
          {t("review.prOff")}
        </Text>
      ) : null}
      {live && review.kind === "failed" ? (
        <Text testID="review-failed" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {t("review.failed", { reason: t(review.reason) })}
        </Text>
      ) : null}
      {project.locations.map((row) => (
        <LocationRow key={row.key} row={row} stale={stale} selected={row.key === selected} onSelect={onSelect} onOpenSession={onOpenSession} review={reading?.rows.get(row.location.id)} />
      ))}
    </View>
  );
}

function DaemonSection({
  group,
  selected,
  onSelect,
  onOpenSession,
  onDialog,
}: {
  group: DaemonGroup;
  selected?: RowKey;
  onSelect: (k: RowKey) => void;
  onOpenSession?: (id: SessionId) => void;
  onDialog?: (dialog: OpenDialog) => void;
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
        <ProjectSection
          key={project.key}
          project={project}
          online={group.daemon.status === "online"}
          stale={stale}
          selected={selected}
          onSelect={onSelect}
          onOpenSession={onOpenSession}
          onDialog={onDialog}
        />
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
  const [dialog, setDialog] = useState<OpenDialog | null>(null);
  const close = useCallback(() => setDialog(null), []);
  const created = useCallback(
    (id: SessionId) => {
      setDialog(null);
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
      <DaemonSection key={group.key} group={group} selected={selected} onSelect={setSelected} onOpenSession={onOpenSession} onDialog={setDialog} />
    ));
  return (
    <View testID="sidebar" accessibilityLabel={t("sidebar.label")} role="navigation" style={{ gap: spacing.md, padding: spacing.md }}>
      {snapshot ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
          <Button mode="contained-tonal" onPress={() => setDialog({ kind: "session" })} accessibilityLabel={t("session.new.action")}>
            {t("session.new.action")}
          </Button>
          <Button mode="outlined" testID="add-project-action" onPress={() => setDialog({ kind: "add-project" })} accessibilityLabel={t("project.add.action")}>
            {t("project.add.action")}
          </Button>
        </View>
      ) : null}
      <AttentionList open={open} onOpenSession={onOpenSession} />
      {dialog?.kind === "session" ? <NewSessionDialog visible locationId={dialog.location} onDismiss={close} onCreated={created} /> : null}
      {dialog?.kind === "add-project" ? <AddProjectDialog onDismiss={close} onAdded={close} /> : null}
      {dialog?.kind === "forget-project" ? <ForgetProjectDialog project={dialog.project} onDismiss={close} onForgotten={close} /> : null}
      {dialog?.kind === "new-worktree" ? (
        // A new worktree is where the user wants to work: offer a session in it at once (US2 independent test).
        <NewWorktreeDialog project={dialog.project} onDismiss={close} onCreated={(location) => setDialog({ kind: "session", location })} />
      ) : null}
      {body}
    </View>
  );
}
