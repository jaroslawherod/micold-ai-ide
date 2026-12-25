// The sidebar (FR-010, FR-011, FR-013): every daemon's projects, worktrees and sessions, grouped
// by daemon and project in the orchestrator's order. An offline daemon stays listed, marked stale.
import React, { useCallback, useEffect, useMemo, useState } from "react";
import { CoordinatorsSection } from "../../coordination/CoordinatorsSection";
import { View } from "react-native";
import { AppButton } from "../../../ui/AppButton";
import { AppText } from "../../../ui/AppText";
import { AppTextField } from "../../../ui/AppTextField";
import { type CloneReason, type DaemonStatus, type LocationId, type Project, type RowKey, type SessionId } from "@micold/protocol";
import { SessionRowContent, WorktreeRowContent, sessionRowLabel, worktreeLabel } from "./LocationRow";
import { IconAction } from "../../../ui/IconAction";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import { OverflowMenu } from "../../../ui/OverflowMenu";
import { LevelBadge } from "./LevelBadge";
import { TreeView } from "./TreeView";
import { sessionLabel } from "../../sessions/label";
import { SetupTag } from "../../workspaces/setup/SetupTag";
import { useT, useTranslator } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { useNow } from "../../../platform/useNow";
import { statusLabel } from "../../fleet/daemonStatus";
import { MemoryBanner } from "../../fleet/MemoryBanner";
import { useDaemonMemory } from "../../fleet/useDaemonMemory";
import { NewSessionDialog, type FirstPromptSource } from "../../sessions/NewSessionDialog";
import { isUsable } from "../../sessions/worktreeChoices";
import { AddProjectDialog } from "../../workspaces/AddProjectDialog";
import { ForgetProjectDialog } from "../../workspaces/ForgetProjectDialog";
import { NewWorktreeDialog } from "../../workspaces/NewWorktreeDialog";
import { ProjectSetupDialog } from "../../workspaces/setup/ProjectSetupDialog";
import { AttentionList } from "../../sessions/attention/AttentionList";
import { useReviewStatus, type ReviewState } from "../../review/useReviewStatus";
import { spacing } from "../../../theme/tokens.generated";
import { useApi } from "../../../platform/api/ApiProvider";
import { useChangingState, useMayChange } from "../../../platform/api/useMayChange";
import { useRequest } from "../../../platform/api/useRequest";
import { useSnapshot } from "./SnapshotProvider";
import { usePickedWorktree, useSidebarState } from "./sidebarState";
import { parallelCount } from "../../coordination/runs/runs";
import { isStale, locationModel, sidebarTree, type LocationRowModel, type ProjectGroup } from "./store";
import { ancestorKeys, buildTree, defaultExpanded, visibleRows, worktreesInOrder, type DaemonTreeRow, type ProjectTreeRow, type TreeRow, type VisibleRow } from "./tree";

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
      <View testID="clone-status" accessible accessibilityRole={clone.state === "failed" ? "alert" : "text"}>
        <AppText role="caption" tone={clone.state === "failed" ? "danger" : "muted"}>
          {clone.state === "cloning" ? t("project.clone.cloning", { repo: clone.repo }) : t("project.clone.failed", { repo: clone.repo, reason })}
        </AppText>
      </View>
      {onDialog && live ? (
        <View style={{ flexDirection: "row", gap: spacing.xs }}>
          {/* In a tree row: out of the tab order, reached with Shift+F10 (2174 SC-003). */}
          {clone.state === "failed" ? (
            <IconAction
              icon="refresh"
              testID="retry-clone-action" compact
              disabled={busy}
              tabbable={false}
              onPress={() => run(() => orchestrator.addProjectByUrl(project.daemonId, `https://github.com/${clone.repo}`), () => {})}
              label={t("project.clone.retryLabel", { name: project.name })}
            />
          ) : null}
          <IconAction icon="delete-outline" testID="remove-project-action" compact disabled={busy} tabbable={false} onPress={() => onDialog({ kind: "forget-project", project })} label={t("project.clone.removeLabel", { name: project.name })} />
        </View>
      ) : null}
      {failure ? (
        <View accessible accessibilityRole="alert">
          <AppText role="caption">{t(failure)}</AppText>
        </View>
      ) : null}
    </View>
  );
}

/** A centred message for the loading, failed and empty states. */
export function Notice({ id, alert = false }: { id: MessageId; alert?: boolean }) {
  const t = useT();
  return (
    <View accessible accessibilityRole={alert ? "alert" : "text"} style={{ padding: spacing.md }}>
      <AppText>{t(id)}</AppText>
    </View>
  );
}

/** Reads a project's review status and hands it up: one hook per project, the rows are flat (#2061 M4c2). */
function ReviewReader({ project, locations, live, onReading }: { project: Project; locations: string; live: boolean; onReading: (id: string, review: ReviewState | undefined) => void }) {
  const review = useReviewStatus(project, locations, live && !project.clone);
  useEffect(() => {
    onReading(project.id, live ? review : undefined);
  }, [project.id, live, review, onReading]);
  useEffect(() => () => onReading(project.id, undefined), [project.id, onReading]);
  return null;
}

function readingOf(review: ReviewState | undefined) {
  return review?.kind === "ready" || review?.kind === "failed" ? review.reading : undefined;
}

function DaemonRowContent({ row, stale }: { row: DaemonTreeRow; stale: boolean }) {
  const { t, formatSince } = useTranslator();
  const updatedAt = useSnapshot((s) => s.updatedAt);
  const now = useNow();
  const memory = useDaemonMemory(row.daemon.id, row.daemon.status);
  return (
    <View style={{ flex: 1, minWidth: 0, paddingVertical: spacing.xs }}>
      <View testID="daemon-header" style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <LevelBadge level="daemon" />
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="bodyStrong" tone="muted" numberOfLines={1}>
            {row.daemon.name}
          </AppText>
        </View>
        <View style={{ flexShrink: 0 }}>
          <AppText role="caption" tone="muted">
            {STATUS_GLYPH[row.daemon.status]} {t(statusLabel(row.daemon.status))}
          </AppText>
        </View>
      </View>
      <MemoryBanner daemonName={row.daemon.name} memory={memory} />
      {stale && updatedAt !== null ? (
        <AppText testID="stale-note" role="caption" tone="muted">
          {t("sidebar.stale", {
            when: formatSince(updatedAt, Math.max(now, updatedAt)),
          })}
        </AppText>
      ) : null}
      {row.children.length === 0 ? (
        <AppText role="caption" tone="muted">
          {t("sidebar.noProjects")}
        </AppText>
      ) : null}
    </View>
  );
}

/** A project row (2174 FR-023): its full name wraps; New worktree is an icon button, Setup and Forget an overflow menu. */
function ProjectRowContent({ row, live, review, onDialog, onSetup }: { row: ProjectTreeRow; live: boolean; review: ReviewState | undefined; onDialog?: (dialog: OpenDialog) => void; onSetup: (project: string) => void }) {
  const t = useT();
  const { project } = row;
  const reading = readingOf(review);
  return (
    <View style={{ flex: 1, minWidth: 0, gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <LevelBadge level="project" />
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText testID="project-header" role="bodyStrong">
            {project.name}
          </AppText>
        </View>
        {onDialog && live && !project.clone ? (
          <>
            <IconAction icon="source-branch-plus" label={t("worktree.new.label", { project: project.name })} onPress={() => onDialog({ kind: "new-worktree", project })} tabbable={false} testID="new-worktree-action" compact />
            <OverflowMenu
              label={t("sidebar.projectActions", { name: project.name })}
              tabbable={false}
              testID="project-actions" compact
              items={[
                // The project's worktrees are read when Setup is pressed: the row may be a memoised one.
                { id: "project-setup-action", label: t("setup.open"), icon: "cog-play-outline", onPress: () => onSetup(project.id) },
                {
                  id: "forget-project-action",
                  label: t("common.forget"),
                  icon: "delete-outline",
                  destructive: true,
                  onPress: () => onDialog({ kind: "forget-project", project }),
                },
              ]}
            />
          </>
        ) : null}
      </View>
      {project.clone ? <CloneRow project={project} live={live} onDialog={onDialog} /> : null}
      {reading && !reading.pullRequests ? (
        // Off is not "no pull request": the daemon did not look (pull request status is off by default).
        <View testID="review-off" accessibilityLabel={t("review.prOffHint")}>
          <AppText role="caption" tone="muted">
            {t("review.prOff")}
          </AppText>
        </View>
      ) : null}
      {live && review?.kind === "failed" ? (
        <AppText testID="review-failed" role="caption" tone="muted">
          {t("review.failed", { reason: t(review.reason) })}
        </AppText>
      ) : null}
    </View>
  );
}

/** The filter box (2174 FR-020, FR-021): it sits in the drawer's header, so it stays while the tree scrolls. */
export function SidebarFilter({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const t = useT();
  return (
    <AppTextField
      testID="sidebar-filter"
      dense
      value={value}
      onChangeText={onChange}
      label={t("sidebar.filter")}
      placeholder={t("sidebar.filter")}
      trailing={value ? { icon: "close", label: t("sidebar.filterClear"), onPress: () => onChange("") } : undefined}
    />
  );
}

const ITEM_TEST_ID: Record<TreeRow["kind"], string> = {
  daemon: "daemon-row",
  project: "project-section",
  worktree: "location-row",
  session: "session-row",
};

export function Sidebar({
  onOpenSession,
  open,
  onOpenChanges,
  onOpenRuns,
  filter = "",
}: {
  onOpenSession?: (id: SessionId) => void;
  open?: SessionId;
  onOpenChanges?: (row: LocationRowModel) => void;
  /** Opens a worktree's Runs screen from its row's count (#1956 FR-007). */
  onOpenRuns?: (id: LocationId) => void;
  /** The filter box's text (2174 FR-020); the box itself is in the drawer's header. */
  filter?: string;
} = {}) {
  const t = useT();
  const { orchestrator } = useApi();
  // A viewer is offered no changing entry point and no setup stream is opened for it (#1736 FR-004).
  const mayChange = useMayChange();
  const snapshot = useSnapshot((s) => s.snapshot);
  const failed = useSnapshot((s) => s.failed);
  const connection = useSnapshot((s) => s.connection);
  const updatedAt = useSnapshot((s) => s.updatedAt);
  // The worktree picked in the tree (also in the phone's modal drawer) is where New session opens (2174 FR-010; 2198 FR-003).
  const pickedLocation = usePickedWorktree((s) => s.location);
  const [dialog, setDialog] = useChangingState<OpenDialog | null>(null);
  // The user's own openings and closings, over the default (daemons, projects, `default` rows); a store, so they survive the page's remount.
  const opened = useSidebarState((s) => s.opened);
  const closed = useSidebarState((s) => s.closed);
  const [reviews, setReviews] = useState<ReadonlyMap<string, ReviewState>>(new Map());
  const onReading = useCallback((id: string, review: ReviewState | undefined) => {
    setReviews((m) => {
      if (m.get(id) === review) return m;
      const next = new Map(m);
      if (review) next.set(id, review);
      else next.delete(id);
      return next;
    });
  }, []);
  const close = useCallback(() => setDialog(null), []);
  const created = useCallback(
    (id: SessionId) => {
      setDialog(null);
      onOpenSession?.(id);
    },
    [onOpenSession],
  );
  const tree = useMemo(() => (snapshot ? buildTree(snapshot) : []), [snapshot]);
  const groups = useMemo(() => new Map((snapshot ? sidebarTree(snapshot) : []).flatMap((d) => d.projects.map((p) => [p.project.id as string, p] as const))), [snapshot]);
  const staleDaemons = useMemo(() => new Set(tree.filter((d) => isStale(d.daemon.status, connection)).map((d) => d.key)), [tree, connection]);
  // The open session's worktree and those above it open each time a session is opened (from the
  // Overview or another session), so its row shows wherever it nests; closing one while that session
  // stays open sticks (M4b, open question of M4a).
  useEffect(() => {
    const { revealedSession, reveal } = useSidebarState.getState();
    if (open === undefined) {
      if (revealedSession !== undefined) reveal(undefined);
      return;
    }
    if (revealedSession === open) return;
    const keys = ancestorKeys(tree, open);
    if (keys) reveal(open, keys);
  }, [open, tree]);
  const expanded = useMemo(() => {
    const keys = defaultExpanded(tree);
    for (const k of opened) keys.add(k);
    for (const k of closed) keys.delete(k);
    return keys;
  }, [tree, opened, closed]);
  const items = useMemo(() => visibleRows(tree, expanded, filter, (s) => sessionLabel(s, t), t("worktree.default")), [tree, expanded, filter, t]);
  // Under a filter every row shown is forced open: opening and closing wait until it is cleared.
  const filtering = filter.trim() !== "";
  const onExpand = useCallback(
    (key: RowKey, on: boolean) => {
      if (filtering) return;
      useSidebarState.getState().setOpen(key, on);
    },
    [filtering],
  );
  // New session opens on the selected worktree, else the open session's (2174 FR-010).
  const selectedLocation = pickedLocation;
  const selected = snapshot && pickedLocation ? worktreesInOrder(snapshot).find((w) => w.row.location.id === pickedLocation)?.row.key : undefined;
  const shownKeys = new Set(items.map((i) => i.key));
  const openSessionKey = open === undefined ? undefined : items.find((i) => i.row.kind === "session" && i.row.session.id === open)?.key;
  const staleOf = (key: RowKey) => staleDaemons.has(key.split("/")[0]!);
  // A memoised row renders again when its own entity changes, or when one of these does.
  const daemonStates = tree.map((d) => `${d.key}:${d.daemon.status}:${staleDaemons.has(d.key)}`).join("\n");
  // Each worktree's parallel count: a session's state changes it, not the worktree row's own entity.
  const runCounts = useMemo(() => new Map(snapshot ? snapshot.locations.map((l) => [l.id as string, parallelCount(snapshot, l.id)] as const) : []), [snapshot]);
  const countsKey = [...runCounts].map(([id, n]) => `${id}:${n}`).join("\n");
  const rowDeps = useMemo(() => ({}), [reviews, daemonStates, t, onOpenChanges, onOpenRuns, countsKey, mayChange]);
  // Setup opens on the project's group as it is when pressed, not as it was when the row last rendered.
  const groupsRef = React.useRef(groups);
  groupsRef.current = groups;
  const openSetup = useCallback((project: string) => {
    const group = groupsRef.current.get(project);
    if (group) setDialog({ kind: "setup", project: group });
  }, []);
  // Actions need the daemon up and the rows fresh.
  const liveOf = (key: RowKey) => !staleOf(key) && tree.find((d) => d.key === key.split("/")[0])?.daemon.status === "online";
  const onActivate = (item: VisibleRow) => {
    const { row } = item;
    if (row.kind === "session") onOpenSession?.(row.session.id);
    else if (row.kind === "worktree") usePickedWorktree.getState().pick(row.location.id);
    else if (item.expandable) onExpand(row.key, !item.expanded);
  };
  const renderItem = (item: VisibleRow) => {
    const { row } = item;
    const stale = staleOf(row.key);
    switch (row.kind) {
      case "daemon":
        return <DaemonRowContent row={row} stale={stale} />;
      case "project":
        return <ProjectRowContent row={row} live={liveOf(row.key)} review={reviews.get(row.project.id)} onDialog={mayChange ? setDialog : undefined} onSetup={openSetup} />;
      case "worktree": {
        const live = liveOf(row.key);
        const group = groups.get(row.project.id);
        return (
          <WorktreeRowContent
            row={locationModel(row)}
            stale={stale}
            review={readingOf(reviews.get(row.project.id))?.rows.get(row.location.id)}
            onNewSession={mayChange && live && isUsable(row.location) ? () => setDialog({ kind: "session", location: row.location.id }) : undefined}
            onOpenChanges={onOpenChanges}
            onOpenSetup={mayChange && live && group && !row.project.clone ? () => openSetup(row.project.id) : undefined}
            runCount={runCounts.get(row.location.id) ?? 0}
            onOpenRuns={onOpenRuns ? (r) => onOpenRuns(r.location.id) : undefined}
          />
        );
      }
      case "session":
        return (
          <SessionRowContent
            row={{ key: row.key, session: row.session }}
            onDismissLostToOom={mayChange && !stale ? () => void orchestrator.dismissLostToOom({ daemon: row.daemon, session: row.session.id }).catch(() => {}) : undefined}
          />
        );
    }
  };
  const labelOf = (item: VisibleRow) => {
    const { row } = item;
    if (row.kind === "worktree") return worktreeLabel(locationModel(row), staleOf(row.key), t);
    if (row.kind === "session") return sessionRowLabel({ key: row.key, session: row.session }, t);
    // What the row shows as text besides its name, so a screen reader hears it too.
    if (row.kind === "daemon") return [row.daemon.name, t(statusLabel(row.daemon.status)), ...(staleOf(row.key) && updatedAt !== null ? [t("sidebar.lastKnown")] : []), ...(row.children.length === 0 ? [t("sidebar.noProjects")] : [])].join(", ");
    const clone = row.project.clone;
    const review = reviews.get(row.project.id);
    return [
      row.project.name,
      ...(clone ? [clone.state === "cloning" ? t("project.clone.cloning", { repo: clone.repo }) : t("project.clone.failed", { repo: clone.repo, reason: t(CLONE_REASON[clone.reason] ?? "project.clone.reason.other") })] : []),
      ...(readingOf(review) && !readingOf(review)!.pullRequests ? [t("review.prOff")] : []),
      ...(liveOf(row.key) && review?.kind === "failed" ? [t("review.failed", { reason: t(review.reason) })] : []),
    ].join(", ");
  };
  let body: React.ReactNode;
  if (failed) body = <Notice id="sidebar.loadFailed" alert />;
  else if (!snapshot) body = <Notice id="sidebar.loading" />;
  else if (snapshot.daemons.length === 0) body = <Notice id="sidebar.empty" />;
  else if (items.length === 0) body = <Notice id="sidebar.noMatches" />;
  else
    body = (
      <TreeView
        testID="sidebar-tree"
        label={t("sidebar.label")}
        items={items}
        onExpand={onExpand}
        onActivate={onActivate}
        renderItem={renderItem}
        labelOf={labelOf}
        itemTestID={(i) => ITEM_TEST_ID[i.row.kind]}
        selectedKey={selected}
        currentKey={openSessionKey}
        dimmed={(i) => staleOf(i.key)}
        sameItem={sameRow}
        deps={rowDeps}
      />
    );
  return (
    <View testID="sidebar" accessibilityLabel={t("sidebar.label")} role="navigation" style={{ gap: spacing.md, padding: spacing.md }}>
      <AttentionList open={open} onOpenSession={onOpenSession} />
      {snapshot ? <CoordinatorsSection /> : null}
      {snapshot
        ? tree.flatMap((d) =>
            d.children.map((p) =>
              p.kind === "project" ? (
                <ReviewReader
                  key={p.key}
                  project={p.project}
                  locations={
                    groups
                      .get(p.project.id)
                      ?.locations.map((l) => l.location.id)
                      .join("\n") ?? ""
                  }
                  live={liveOf(p.key)}
                  onReading={onReading}
                />
              ) : null,
            ),
          )
        : null}
      <WhenMayChange>
        {dialog?.kind === "session" ? (
          <NewSessionDialog visible locationId={dialog.location} preferredLocationId={selectedLocation} openSession={open} firstPrompt={dialog.firstPrompt} onNewWorktree={(project) => setDialog({ kind: "new-worktree", project })} onDismiss={close} onCreated={created} />
        ) : null}
        {dialog?.kind === "add-project" ? <AddProjectDialog onDismiss={close} onAdded={close} /> : null}
        {dialog?.kind === "forget-project" ? <ForgetProjectDialog project={dialog.project} onDismiss={close} onForgotten={close} /> : null}
        {dialog?.kind === "new-worktree" ? (
          // A new worktree is where the user wants to work: offer a session in it at once (US2 independent test).
          <NewWorktreeDialog
            project={dialog.project}
            onDismiss={close}
            onCreated={(location, issueTitle, issueBody) =>
              setDialog({
                kind: "session",
                location,
                firstPrompt: {
                  daemon: dialog.project.daemonId,
                  project: dialog.project.id,
                  issueTitle,
                  issueBody,
                },
              })
            }
          />
        ) : null}
        {dialog?.kind === "setup" ? <ProjectSetupDialog project={dialog.project.project} locations={dialog.project.locations.map((l) => l.location)} onDismiss={close} /> : null}
      </WhenMayChange>
      {body}
      {snapshot && mayChange ? (
        // A closed or filtered-out worktree still follows its setup runs, so a failure still notifies (#2061 M6a2b).
        <View style={{ display: "none" }} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
          {worktreesInOrder(snapshot)
            .filter((w) => !shownKeys.has(w.row.key) && liveOf(w.row.key) && !w.project.clone && groups.has(w.project.id))
            .map((w) => (
              <SetupTag
                key={w.row.key}
                row={locationModel(w.row)}
                onOpen={() =>
                  setDialog({
                    kind: "setup",
                    project: groups.get(w.project.id)!,
                  })
                }
              />
            ))}
        </View>
      ) : null}
      {/* Add project at the tree's end (2174 FR-021); New session is the drawer's FAB. */}
      {snapshot && mayChange ? (
        <View style={{ alignSelf: "flex-start" }}>
          <AppButton compact icon="folder-plus-outline" testID="add-project-action" label={t("project.add.action")} onPress={() => setDialog({ kind: "add-project" })} />
        </View>
      ) : null}
      {items.length > 0 ? (
        <AppText testID="sidebar-legend" role="caption" tone="muted">
          {t("sidebar.legend")}
        </AppText>
      ) : null}
    </View>
  );
}

/** Same entity, same place in the tree: the row shows the same thing. */
function sameRow(a: VisibleRow, b: VisibleRow): boolean {
  if (a.key !== b.key || a.parentKey !== b.parentKey || a.level !== b.level || a.expanded !== b.expanded || a.expandable !== b.expandable || a.setSize !== b.setSize || a.posInSet !== b.posInSet || a.row.kind !== b.row.kind) return false;
  const x = a.row;
  const y = b.row;
  if (x.kind === "daemon" && y.kind === "daemon") return x.daemon === y.daemon && x.children.length === y.children.length;
  if (x.kind === "project" && y.kind === "project") return x.project === y.project;
  if (x.kind === "worktree" && y.kind === "worktree") return x.location === y.location && x.project === y.project;
  return x.kind === "session" && y.kind === "session" && x.session === y.session;
}
