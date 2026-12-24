// Home (US2, US3; 2174 US2, US11): under the app's top app bar, from 600 px the MD3 navigation drawer
// (the New session FAB, the Overview destination, the sidebar and Add project) beside the content
// pane; below 600 px one level at a time (FR-005): the list level is the Overview with a floating New
// session FAB, the detail level a session or a worktree's Changes alone, and the navigation icon opens
// the drawer's contents in a modal drawer. What the pane shows is in the address (history.ts).
import React, { useCallback, useEffect, useRef, useState } from "react";
import type { LocationId, SessionId } from "@micold/protocol";
import { ScrollView, View, type NativeScrollEvent, type NativeSyntheticEvent } from "react-native";
import { Snackbar } from "react-native-paper";
import { RAIL_WIDTH } from "../../src/features/platform/shell/NavigationRail";
import { FAB_RESERVE, NewSessionFab } from "../../src/features/platform/shell/NewSessionFab";
import { useChangingState } from "../../src/platform/api/useMayChange";
import { WhenMayChange } from "../../src/ui/WhenMayChange";
import { useSessionHistory } from "../../src/features/platform/navigation/history";
import { neighbourSession } from "../../src/features/platform/navigation/matches";
import { QuickSwitcher } from "../../src/features/platform/navigation/QuickSwitcher";
import { StatusBar } from "../../src/features/platform/navigation/StatusBar";
import { ChangesView } from "../../src/features/review/ChangesView";
import { RunsView } from "../../src/features/coordination/runs/RunsView";
import { AddProjectDialog } from "../../src/features/workspaces/AddProjectDialog";
import { NewSessionHost } from "../../src/features/sessions/NewSessionHost";
import { Overview } from "../../src/features/platform/overview/Overview";
import { SessionContent } from "../../src/features/sessions/SessionContent";
import { AppShell } from "../../src/features/platform/shell/AppShell";
import { useShellDrawer } from "../../src/features/platform/shell/useShellDrawer";
import type { LocationRowModel } from "../../src/features/platform/sidebar/store";
import { Notice } from "../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider, useSnapshot } from "../../src/features/platform/sidebar/SnapshotProvider";
import { seenSessions, usePickedWorktree } from "../../src/features/platform/sidebar/sidebarState";
import { useT } from "../../src/i18n/IntlProvider";
import { useTitle } from "../../src/i18n/useTitle";
import { usePreferences } from "../../src/platform/preferences";
import { useLayout } from "../../src/theme/layout";
import { spacing } from "../../src/theme/tokens.generated";

export default function Index() {
  return (
    <SnapshotProvider>
      <Home />
    </SnapshotProvider>
  );
}

/** The least height an open session gets before its pane scrolls as a whole: a terminal's 320 px
 * minimum and its frame, the session header and its gap, in px. */
const MIN_SESSION_HEIGHT = 600;

/** The list's scroll offset (FR-005): kept while a detail level is shown and restored on return.
 * Module state, not a ref: the router mounts the screen afresh for each history entry. `saved` is
 * taken when the list is left, since the press that leaves it can scroll it back to its top first. */
const listMemory = { offset: 0, saved: 0 };

function Home() {
  const t = useT();
  const { width: windowWidth, wide } = useLayout();
  const collapsed = usePreferences((s) => s.drawerCollapsed);
  const drawerWidth = usePreferences((s) => s.drawerWidth);
  const width = windowWidth - (wide ? (collapsed ? RAIL_WIDTH : drawerWidth) : 0);
  useTitle("app.title");
  const history = useSessionHistory();
  const setOpen = history.go;
  const snapshot = useSnapshot((s) => s.snapshot);
  // A session named by the URL or history that is gone (or never was) shows the Overview (T087).
  const open = history.open && (!snapshot || snapshot.sessions.some((s) => s.id === history.open)) ? history.open : undefined;
  // The worktree whose Changes view fills the content pane (#2098), by its address (2174 FR-030).
  const changesLocation = history.changes ? snapshot?.locations.find((l) => l.id === history.changes) : undefined;
  const changesProject = changesLocation ? snapshot?.projects.find((p) => p.id === changesLocation.projectId) : undefined;
  const changesOf = changesLocation && changesProject ? { project: changesProject, location: changesLocation } : undefined;
  // The worktree whose Runs screen fills the pane (#1956), by its address; an unknown one shows the list.
  const runsLocation = history.runs ? snapshot?.locations.find((l) => l.id === history.runs) : undefined;
  const runsProject = runsLocation ? snapshot?.projects.find((p) => p.id === runsLocation.projectId) : undefined;
  const runsOf = runsLocation && runsProject ? { project: runsProject, location: runsLocation } : undefined;
  const onListNow = useRef(true);
  const leaveList = useCallback(() => {
    if (onListNow.current) listMemory.saved = listMemory.offset;
  }, []);
  const openChanges = useCallback(
    (row: LocationRowModel) => {
      leaveList();
      history.openChanges(row.location.id);
    },
    [history.openChanges, leaveList],
  );
  const openRuns = useCallback(
    (id: LocationId) => {
      leaveList();
      history.openRuns(id);
    },
    [history.openRuns, leaveList],
  );
  // Only a session the snapshot listed and then dropped has ended: a new one may not be listed yet.
  // The set outlives the page's remount for each `?session=` entry (2198 FR-004).
  for (const s of snapshot?.sessions ?? []) seenSessions.add(s.id);
  const gone = history.open !== undefined && open === undefined && seenSessions.has(history.open);
  // The phone says why its session went away (FR-005): ended elsewhere, in another window.
  const [endedNotice, setEndedNotice] = useState(false);
  // Its entry is replaced, so Back skips a session that has ended.
  useEffect(() => {
    if (history.open !== undefined && !gone) setEndedNotice(false);
  }, [history.open, gone]);
  useEffect(() => {
    if (!gone) return;
    setEndedNotice(true);
    history.replace(undefined);
  }, [gone, history.replace]);
  const step = useCallback(
    (by: 1 | -1) => {
      const next = snapshot ? neighbourSession(snapshot, open, by) : undefined;
      if (next) setOpen(next);
    },
    [snapshot, open, setOpen],
  );
  // The session pane's height as laid out, for its least height below.
  const [paneHeight, setPaneHeight] = useState(0);
  const [switcher, setSwitcher] = useState(false);
  // New session from the FAB or the Overview's empty state, Add project from that empty state (2174 T007).
  const [overviewDialog, setOverviewDialog] = useChangingState<"session" | "add-project" | null>(null);
  const closeOverviewDialog = useCallback(() => setOverviewDialog(null), []);
  // The FAB's New session opens on the worktree picked in the tree (2174 FR-010), kept after the modal drawer closes (2198 FR-003).
  const selectedLocation = usePickedWorktree((s) => s.location);
  const showSwitcher = useCallback(() => setSwitcher(true), []);
  // Collapsed to the rail, or narrowed below 600 px, the tree and its selection are out of sight: New
  // session falls back to the open session's worktree (FR-010). Runs on that change only, not at mount (a
  // remount keeps a pick) and not on a pick in the phone's modal drawer (2198 FR-003).
  const hiddenBefore = useRef(!wide || collapsed);
  useEffect(() => {
    const hidden = !wide || collapsed;
    if (hidden && !hiddenBefore.current) usePickedWorktree.getState().pick(undefined);
    hiddenBefore.current = hidden;
  }, [wide, collapsed]);
  const openSession = useCallback(
    (id: SessionId) => {
      setOverviewDialog(null);
      setEndedNotice(false);
      // A session opened elsewhere ends the pick (FR-003).
      usePickedWorktree.getState().pick(undefined);
      leaveList();
      setOpen(id);
    },
    [setOpen, leaveList],
  );
  const showOverview = useCallback(() => setOpen(undefined), [setOpen]);
  // Content scrolled under the top app bar gives it the scrolled-under tone (FR-041).
  const [scrolled, setScrolled] = useState(false);
  const level = open ? `session:${open}` : changesOf ? `changes:${changesOf.location.id}` : runsOf ? `runs:${runsOf.location.id}` : "list";
  const onList = level === "list";
  onListNow.current = onList;
  // The offset the list is being put back at, until a scroll event reports it there (its rows may still
  // be loading: it tries again every 50 ms and on each new content size), or a second passes.
  const restore = useRef<number | undefined>(undefined);
  const listScroll = useRef<React.ComponentRef<typeof ScrollView>>(null);
  const putBack = useCallback(() => {
    if (restore.current !== undefined) listScroll.current?.scrollTo({ y: restore.current, animated: false });
  }, []);
  const onScroll = useCallback(
    (e: NativeSyntheticEvent<NativeScrollEvent>) => {
      const y = e.nativeEvent.contentOffset.y;
      setScrolled(y > 0);
      if (!onList) return;
      if (restore.current === undefined) listMemory.offset = y;
      else if (Math.abs(y - restore.current) < 1) {
        // Restored once: a later return to the list by another path starts at its top. Cleared only
        // when the list is there, not when the effect starts: a level shown and dropped before it is
        // (a transient render or a remount) would otherwise take the offset with it.
        restore.current = undefined;
        listMemory.saved = 0;
      }
    },
    [onList],
  );
  // A new level starts at its top; the list at the offset it was left at.
  useEffect(() => {
    const y = listMemory.saved;
    setScrolled(onList && y > 0);
    if (!onList || y === 0) return;
    restore.current = y;
    listMemory.offset = y;
    const tries = setInterval(() => (restore.current === undefined ? clearInterval(tries) : putBack()), 50);
    const done = setTimeout(() => (restore.current = undefined), 1000);
    return () => {
      clearInterval(tries);
      clearTimeout(done);
      restore.current = undefined;
    };
  }, [level, putBack]);
  // Leaving the narrow layout gives the modal drawer's entry up: the standard drawer shows instead.
  useEffect(() => {
    if (wide && history.drawer) history.closeDrawer();
  }, [wide, history.drawer, history.closeDrawer]);
  const online = snapshot?.daemons.some((d) => d.status === "online") ?? false;
  const newSession = useCallback(() => setOverviewDialog("session"), []);
  // Alt+N with no daemon online opens no dialog and says why (#2198 FR-009).
  const [noDaemonToast, setNoDaemonToast] = useState(false);
  // Before the first snapshot nothing is known: no toast then.
  const newSessionShortcut = online ? newSession : () => snapshot && setNoDaemonToast(true);
  const fab = (variant: "floating") => (
    <NewSessionFab
      variant={variant}
      label={t("session.new.action")}
      onPress={newSession}
      {...(online ? {} : { disabledReason: t("session.new.noDaemon") })}
    />
  );
  const drawer = useShellDrawer({
    onList,
    open,
    view: level,
    online,
    onNewSession: newSession,
    onOverview: showOverview,
    onOpenSession: openSession,
    onOpenChanges: openChanges,
    onOpenRuns: openRuns,
    modalOpen: history.drawer && !wide,
    onModalOpen: history.openDrawer,
    onModalClose: history.closeDrawer,
  });
  const pad = spacing.lg;
  const estimatedWidth = width - 2 * pad;
  const content = runsOf ? (
    <View testID="overview-pane" style={{ minWidth: 0, padding: pad }}>
      <RunsView project={runsOf.project} location={runsOf.location} onBack={history.up} onOpenSession={openSession} />
    </View>
  ) : changesOf ? (
    <View testID="overview-pane" style={{ minWidth: 0, padding: pad }}>
      <ChangesView
        project={changesOf.project}
        location={changesOf.location}
        width={estimatedWidth}
        onClose={() => (history.file === undefined ? history.up() : history.replace(undefined))}
        {...(history.file !== undefined ? { file: history.file } : {})}
        onFile={history.openFile}
      />
    </View>
  ) : open ? (
    // An open session fills the pane and scrolls inside it, its composer pinned below (2174 FR-027);
    // its header sits right under the top app bar (FR-042, SC-002).
    <View testID="overview-pane" style={{ flex: 1, minWidth: 0, minHeight: 0, paddingHorizontal: pad, paddingVertical: spacing.sm }}>
      <SessionContent
        sessionId={open}
        wide={wide}
        focus={!history.fromHistory}
        onBack={history.up}
        onOpenChanges={(location) => history.openChanges(location)}
        onEnded={() => history.replace(undefined)}
        onOpenSession={openSession}
      />
    </View>
  ) : (
    <View testID="overview-pane" style={{ minWidth: 0, padding: pad, paddingBottom: wide ? pad : FAB_RESERVE }}>
      {!wide && endedNotice ? <Notice id="session.endedElsewhere" /> : null}
      <Overview
        wide={wide}
        estimatedWidth={estimatedWidth}
        onOpenSession={openSession}
        onOpenChanges={openChanges}
        onOpenRuns={openRuns}
        onAddProject={() => setOverviewDialog("add-project")}
        onNewSession={() => setOverviewDialog("session")}
      />
    </View>
  );
  return (
    <>
      <AppShell onGoTo={showSwitcher} onStep={step} onNewSession={newSessionShortcut} scrolled={scrolled} drawer={drawer} onHome={() => setOpen(undefined)}>
        <View testID="home-body" style={{ flex: 1, minHeight: 0 }}>
          {open ? (
            // Below MIN_SESSION_HEIGHT (a short window) the session pane scrolls as a whole, so a
            // terminal's minimum height or the composer is never cut off (Review A M1b F3).
            <ScrollView
              key={level}
              testID="session-scroll"
              style={{ flex: 1 }}
              onLayout={(e) => setPaneHeight(e.nativeEvent.layout.height)}
              onScroll={onScroll}
              scrollEventThrottle={16}
              contentContainerStyle={paneHeight > 0 ? { height: Math.max(paneHeight, MIN_SESSION_HEIGHT) } : { flexGrow: 1 }}
            >
              {content}
            </ScrollView>
          ) : (
            // Focusable so the keyboard can scroll it whatever it shows (axe scrollable-region-focusable).
            <ScrollView
              key={level}
              ref={onList ? listScroll : undefined}
              testID={onList ? "home-scroll" : runsOf ? "runs-scroll" : "changes-scroll"}
              focusable
              accessibilityLabel={onList ? t("overview.title") : undefined}
              style={{ flex: 1 }}
              onScroll={onScroll}
              onContentSizeChange={onList ? putBack : undefined}
              scrollEventThrottle={16}
            >
              {content}
            </ScrollView>
          )}
          {/* The phone's list level has the floating FAB (FR-038); a detail level has none. */}
          {!wide && onList ? <WhenMayChange>{fab("floating")}</WhenMayChange> : null}
        </View>
        <StatusBar open={open} onOpenSession={openSession} />
      </AppShell>
      {overviewDialog === "session" ? <NewSessionHost preferredLocationId={selectedLocation} openSession={open} onDismiss={closeOverviewDialog} onCreated={openSession} /> : null}
      {overviewDialog === "add-project" ? <AddProjectDialog onDismiss={closeOverviewDialog} onAdded={closeOverviewDialog} /> : null}
      <QuickSwitcher visible={switcher} onDismiss={() => setSwitcher(false)} onOpen={setOpen} />
      <Snackbar testID="no-daemon-toast" visible={noDaemonToast} onDismiss={() => setNoDaemonToast(false)} duration={5000} accessibilityLiveRegion="polite">
        {t("session.new.noDaemon")}
      </Snackbar>
    </>
  );
}
