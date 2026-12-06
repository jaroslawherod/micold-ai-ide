// The sidebar (FR-010, FR-011, FR-013): every daemon's projects, worktrees and sessions, grouped
// by daemon and project in the orchestrator's order. An offline daemon stays listed, marked stale.
import React, { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import { type CloneReason, type DaemonStatus, type LocationId, type Project, type RowKey, type SessionId } from "@micold/protocol";
import { LocationRow } from "../../components/LocationRow";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useNow } from "../../platform/useNow";
import { statusLabel } from "./daemonStatus";
import { NewSessionDialog, type FirstPromptSource } from "../session/NewSessionDialog";
import { AddProjectDialog } from "../projects/AddProjectDialog";
import { ForgetProjectDialog } from "../projects/ForgetProjectDialog";
import { NewWorktreeDialog } from "../projects/NewWorktreeDialog";
import { ProjectSetupDialog } from "../setup/ProjectSetupDialog";
import { AttentionList } from "../attention/AttentionList";
import { useReviewStatus } from "../review/useReviewStatus";
import { spacing } from "../../theme/tokens.generated";
import { useApi } from "../../api/ApiProvider";
import { useRequest } from "../projects/useRequest";
import { useSnapshot } from "./SnapshotProvider";
import { isStale, sidebarTree, type DaemonGroup, type LocationRowModel, type ProjectGroup } from "./store";

/** The dialog the sidebar shows, if any (#2061 M4b). */
type OpenDialog =
  | { kind: "session"; location?: LocationId; firstPrompt?: FirstPromptSource }
  | { kind: "add-project" }
  | { kind: "forget-project"; project: Project }
  | { kind: "new-worktree"; project: Project }
  | { kind: "setup"; project: ProjectGroup };

const STATUS_GLYPH: Record<DaemonStatus, string> = { online: "●", offline: "○", "needs-update": "▲" };

const CLONE_REASON: Record<CloneReason, MessageId> = {
  not_found_or_no_access: "project.clone.reason.notFoundOrNoAccess",
  unreachable: "project.clone.reason.unreachable",
  disk_full: "project.clone.reason.diskFull",
  interrupted: "project.clone.reason.interrupted",
  other: "project.clone.reason.other",
};

/** A project cloning by URL, or whose clone failed, with Retry and Remove (#2081 FR-005, FR-008). */
function CloneRow({ project, live, onDialog }: { project: Project; live: boolean; onDialog?: (dialog: OpenDialog) => void }) {
  const t = useT();
  const theme = useTheme();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useRequest();
  const clone = project.clone!;
  // A Retry refusal belongs to the failed clone: it goes once the clone leaves `failed`.
  useEffect(() => {
    if (clone.state !== "failed") clear();
  }, [clone.state, clear]);
  // The wire is not validated: an unknown reason gets the generic one.
  const reason = clone.state === "failed" ? t(CLONE_REASON[clone.reason] ?? "project.clone.reason.other") : "";
  return (
    <View style={{ gap: spacing.xs }}>
      <Text testID="clone-status" accessibilityRole={clone.state === "failed" ? "alert" : "text"} variant="bodySmall" style={{ color: clone.state === "failed" ? theme.colors.error : theme.colors.onSurfaceVariant }}>
        {clone.state === "cloning" ? t("project.clone.cloning", { repo: clone.repo }) : t("project.clone.failed", { repo: clone.repo, reason })}
      </Text>
      {onDialog && live ? (
        <View style={{ flexDirection: "row", gap: spacing.xs }}>
          {clone.state === "failed" ? (
            <Button
              compact
              testID="retry-clone-action"
              disabled={busy}
              onPress={() => run(() => orchestrator.addProjectByUrl(project.daemonId, `https://github.com/${clone.repo}`), () => {})}
              accessibilityLabel={t("project.clone.retryLabel", { name: project.name })}
            >
              {t("project.clone.retry")}
            </Button>
          ) : null}
          <Button compact testID="remove-project-action" disabled={busy} onPress={() => onDialog({ kind: "forget-project", project })} accessibilityLabel={t("project.clone.removeLabel", { name: project.name })}>
            {t("common.remove")}
          </Button>
        </View>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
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
  open,
  onOpenChanges,
}: {
  project: ProjectGroup;
  online: boolean;
  stale: boolean;
  selected?: RowKey;
  onSelect: (k: RowKey) => void;
  onOpenSession?: (id: SessionId) => void;
  onDialog?: (dialog: OpenDialog) => void;
  open?: SessionId;
  onOpenChanges?: (row: LocationRowModel) => void;
}) {
  const t = useT();
  const theme = useTheme();
  const live = online && !stale;
  const review = useReviewStatus(project.project, project.locations.map((l) => l.location.id).join("\n"), live && !project.project.clone);
  const reading = !live ? undefined : review.kind === "ready" ? review.reading : review.kind === "failed" ? review.reading : undefined;
  const setupOf = project.project.clone ? undefined : onDialog;
  // The project group changes with the snapshot: the callback stays as long as the dialog opener does.
  const group = React.useRef(project);
  group.current = project;
  const openSetup = useCallback(() => setupOf?.({ kind: "setup", project: group.current }), [setupOf]);
  return (
    <View testID="project-section" style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <Text testID="project-header" variant="labelLarge" numberOfLines={1} style={{ color: theme.colors.onSurfaceVariant, flex: 1, minWidth: 0 }}>
          {project.project.name}
        </Text>
        {onDialog && live && !project.project.clone ? (
          <>
            <Button compact testID="new-worktree-action" onPress={() => onDialog({ kind: "new-worktree", project: project.project })} accessibilityLabel={t("worktree.new.label", { project: project.project.name })}>
              {t("worktree.new.action")}
            </Button>
            <Button compact testID="project-setup-action" onPress={() => onDialog({ kind: "setup", project })} accessibilityLabel={t("setup.open.label", { project: project.project.name })}>
              {t("setup.open")}
            </Button>
            <Button compact testID="forget-project-action" onPress={() => onDialog({ kind: "forget-project", project: project.project })} accessibilityLabel={t("project.forget.label", { name: project.project.name })}>
              {t("common.forget")}
            </Button>
          </>
        ) : null}
      </View>
      {project.project.clone ? <CloneRow project={project.project} live={live} onDialog={onDialog} /> : null}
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
        <LocationRow key={row.key} row={row} stale={stale} selected={row.key === selected} onSelect={onSelect} onOpenSession={onOpenSession} openSession={open} review={reading?.rows.get(row.location.id)} onOpenChanges={onOpenChanges} onOpenSetup={live && setupOf ? openSetup : undefined} />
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
  open,
  onOpenChanges,
}: {
  group: DaemonGroup;
  selected?: RowKey;
  onSelect: (k: RowKey) => void;
  onOpenSession?: (id: SessionId) => void;
  onDialog?: (dialog: OpenDialog) => void;
  open?: SessionId;
  onOpenChanges?: (row: LocationRowModel) => void;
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
          open={open}
          onOpenChanges={onOpenChanges}
        />
      ))}
    </View>
  );
}

export function Sidebar({
  onOpenSession,
  open,
  onOpenChanges,
  onSelectLocation,
}: {
  onOpenSession?: (id: SessionId) => void;
  open?: SessionId;
  onOpenChanges?: (row: LocationRowModel) => void;
  /** The worktree selected in the tree, for the drawer's New session FAB (2174 FR-010). */
  onSelectLocation?: (id: LocationId | undefined) => void;
} = {}) {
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
  // New session opens on the selected worktree, else the open session's (2174 FR-010).
  const selectedLocation = snapshot && selected ? sidebarTree(snapshot).flatMap((d) => d.projects.flatMap((p) => p.locations)).find((l) => l.key === selected)?.location.id : undefined;
  useEffect(() => onSelectLocation?.(selectedLocation), [selectedLocation, onSelectLocation]);
  let body: React.ReactNode;
  if (failed) body = <Notice id="sidebar.loadFailed" alert />;
  else if (!snapshot) body = <Notice id="sidebar.loading" />;
  else if (snapshot.daemons.length === 0) body = <Notice id="sidebar.empty" />;
  else
    body = sidebarTree(snapshot).map((group) => (
      <DaemonSection key={group.key} group={group} selected={selected} onSelect={setSelected} onOpenSession={onOpenSession} onDialog={setDialog} open={open} onOpenChanges={onOpenChanges} />
    ));
  return (
    <View testID="sidebar" accessibilityLabel={t("sidebar.label")} role="navigation" style={{ gap: spacing.md, padding: spacing.md }}>
      <AttentionList open={open} onOpenSession={onOpenSession} />
      {dialog?.kind === "session" ? (
        <NewSessionDialog visible locationId={dialog.location} preferredLocationId={selectedLocation} openSession={open} firstPrompt={dialog.firstPrompt} onDismiss={close} onCreated={created} />
      ) : null}
      {dialog?.kind === "add-project" ? <AddProjectDialog onDismiss={close} onAdded={close} /> : null}
      {dialog?.kind === "forget-project" ? <ForgetProjectDialog project={dialog.project} onDismiss={close} onForgotten={close} /> : null}
      {dialog?.kind === "new-worktree" ? (
        // A new worktree is where the user wants to work: offer a session in it at once (US2 independent test).
        <NewWorktreeDialog
          project={dialog.project}
          onDismiss={close}
          onCreated={(location, issueTitle) => setDialog({ kind: "session", location, firstPrompt: { daemon: dialog.project.daemonId, project: dialog.project.id, issueTitle } })}
        />
      ) : null}
      {dialog?.kind === "setup" ? <ProjectSetupDialog project={dialog.project.project} locations={dialog.project.locations.map((l) => l.location)} onDismiss={close} /> : null}
      {body}
      {/* Add project at the tree's end (2174 FR-021); New session is the drawer's FAB. */}
      {snapshot ? (
        <Button mode="text" icon="folder-plus-outline" testID="add-project-action" onPress={() => setDialog({ kind: "add-project" })} accessibilityLabel={t("project.add.action")} style={{ alignSelf: "flex-start" }}>
          {t("project.add.action")}
        </Button>
      ) : null}
    </View>
  );
}
