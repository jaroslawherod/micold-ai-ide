// All sessions (#2989 US3; US2, US3; 2174 US2, US11), at `/sessions`: the former main screen. Under the app's top app bar, from 600 px the MD3 navigation drawer
// (the New session FAB, the Overview destination, the sidebar and Add project) beside the content
// pane; below 600 px one level at a time (FR-005): the list level is the Overview with a floating New
// session FAB, the detail level a session or a worktree's Changes alone, and the navigation icon opens
// the drawer's contents in a modal drawer. What the pane shows is in the address (history.ts).
import React, { useCallback, useEffect, useRef, useState } from "react";
import type { LocationId, SessionId } from "@micold/protocol";
import { ScrollView, View, type NativeScrollEvent, type NativeSyntheticEvent } from "react-native";
import { RAIL_WIDTH } from "../../src/features/platform/shell/NavigationRail";
import { FAB_RESERVE, NewSessionFab } from "../../src/features/platform/shell/NewSessionFab";
import { useChangingState } from "../../src/platform/api/useMayChange";
import { WhenMayChange } from "../../src/ui/WhenMayChange";
import { useSessionHistory } from "../../src/features/platform/navigation/history";
import { CHANGES_PANEL_WIDTH, ChangesPanel, fitsBeside } from "../../src/features/review/ChangesPanel";
import { RunsView } from "../../src/features/coordination/runs/RunsView";
import { AddProjectDialog } from "../../src/features/workspaces/AddProjectDialog";
import { Overview } from "../../src/features/platform/overview/Overview";
import { SessionContent } from "../../src/features/sessions/SessionContent";
import { forgetReadingPlaces } from "../../src/features/sessions/transcript/readingPlace";
import { AppShell } from "../../src/features/platform/shell/AppShell";
import { useSessionActions } from "../../src/features/platform/shell/useSessionActions";
import { useShellDrawer } from "../../src/features/platform/shell/useShellDrawer";
import type { LocationRowModel } from "../../src/features/platform/sidebar/store";
import { Notice } from "../../src/features/platform/sidebar/Sidebar";
import { QuestionNotifier } from "../../src/features/coordination/QuestionNotifier";
import { SnapshotProvider, useSnapshot } from "../../src/features/platform/sidebar/SnapshotProvider";
import { seenSessions, usePickedWorktree } from "../../src/features/platform/sidebar/sidebarState";
import { useT } from "../../src/i18n/IntlProvider";
import { useTitle } from "../../src/i18n/useTitle";
import { usePreferences } from "../../src/platform/preferences";
import { useLayout } from "../../src/theme/layout";
import { spacing } from "../../src/theme/tokens.generated";

export default function Sessions() {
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
  const history = useSessionHistory("/sessions");
  const setOpen = history.go;
  const snapshot = useSnapshot((s) => s.snapshot);
  // A session named by the URL or history that is gone (or never was) shows the Overview (T087).
  const open = history.open && (!snapshot || snapshot.sessions.some((s) => s.id === history.open)) ? history.open : undefined;
  // The worktree whose Changes view is open (#2098), by its address (2174 FR-030): beside the list or
  // the session where there is room (#2381 M5.5), else filling the content pane.
  const changesLocation = history.changes ? snapshot?.locations.find((l) => l.id === history.changes) : undefined;
  const changesProject = changesLocation ? snapshot?.projects.find((p) => p.id === changesLocation.projectId) : undefined;
  const changesOf = changesLocation && changesProject ? { project: changesProject, location: changesLocation } : undefined;
  // The worktree whose Runs screen fills the pane (#1956), by its address; an unknown one shows the list.
  const runsLocation = history.runs ? snapshot?.locations.find((l) => l.id === history.runs) : undefined;
  const runsProject = runsLocation ? snapshot?.projects.find((p) => p.id === runsLocation.projectId) : undefined;
  const runsOf = runsLocation && runsProject ? { project: runsProject, location: runsLocation } : undefined;
  const beside = changesOf !== undefined && fitsBeside(width);
  const full = beside ? undefined : changesOf;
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
    history.leaveSession();
  }, [gone, history.leaveSession]);
  // A transcript's reading place outlives only the Changes over its session (#3046).
  useEffect(() => forgetReadingPlaces(history.open), [history.open]);
  // The session pane's height as laid out, for its least height below.
  const [paneHeight, setPaneHeight] = useState(0);
  // Add project from the Overview's empty state (2174 T007).
  const [addingProject, setAddingProject] = useChangingState(false);
  // The FAB's New session opens on the worktree picked in the tree (2174 FR-010), kept after the modal drawer closes (2198 FR-003).
  const selectedLocation = usePickedWorktree((s) => s.location);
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
  const level = full ? `changes:${full.location.id}` : open ? `session:${open}` : runsOf ? `runs:${runsOf.location.id}` : "list";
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
        // Kept beside the Changes panel: closing that mounts the screen afresh.
        if (!beside) listMemory.saved = 0;
      }
    },
    [onList, beside],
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
  const { noDaemon, newSession, shell, dialogs } = useSessionActions({ open, onOpen: setOpen, onCreated: openSession, preferredLocation: selectedLocation });
  const fab = (variant: "floating") => (
    <NewSessionFab
      variant={variant}
      label={t("session.new.action")}
      onPress={newSession}
      {...(noDaemon === undefined ? {} : { disabledReason: noDaemon })}
    />
  );
  const drawer = useShellDrawer({
    onList,
    open,
    view: level,
    noDaemon,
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
  const estimatedWidth = width - (beside ? CHANGES_PANEL_WIDTH : 0) - 2 * pad;
  // A file's level closes to what is behind the view, as the view itself does.
  const closeChanges = () => {
    // The list beside the panel comes back where it was scrolled to.
    if (beside) leaveList();
    if (history.file === undefined) history.up();
    else history.replace(open);
  };
  const content = runsOf && !full ? (
    <View testID="overview-pane" style={{ minWidth: 0, padding: pad }}>
      <RunsView project={runsOf.project} location={runsOf.location} onBack={history.up} onOpenSession={openSession} />
    </View>
  ) : open ? (
    // An open session fills the pane and scrolls inside it, its composer pinned below (2174 FR-027);
    // its header sits right under the top app bar (FR-042, SC-002).
    <View testID="overview-pane" style={{ flex: 1, minWidth: 0, minHeight: 0, paddingHorizontal: pad, paddingVertical: spacing.sm }}>
      <SessionContent
        sessionId={open}
        // Two sessions side by side need the room the panel takes.
        wide={wide && (!beside || fitsBeside(width - CHANGES_PANEL_WIDTH))}
        focus={!history.fromHistory && !changesOf}
        // Back is up to the list, also past a Changes panel.
        onBack={history.changes ? () => history.replace(undefined) : history.up}
        onOpenChanges={(location) => history.openChanges(location)}
        onEnded={history.leaveSession}
        onOpenSession={history.changes ? history.switchSession : openSession}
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
        onAddProject={() => setAddingProject(true)}
        onNewSession={newSession}
      />
    </View>
  );
  return (
    <>
      <QuestionNotifier />
      <AppShell {...shell} scrolled={scrolled} drawer={drawer}>
        <View testID="home-body" style={{ flex: 1, minHeight: 0, flexDirection: "row" }}>
          {full ? null : (
          <View style={{ flex: 1, minWidth: 0, minHeight: 0 }}>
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
              testID={onList ? "home-scroll" : "runs-scroll"}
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
          )}
          {/* One place in the tree whether it fills the pane or sits beside, so a resize keeps what is typed. */}
          {changesOf ? (
            <ChangesPanel
              key={changesOf.location.id}
              project={changesOf.project}
              location={changesOf.location}
              {...(history.task ? { task: history.task } : {})}
              onClose={closeChanges}
              {...(full ? { full: { width: estimatedWidth, padding: pad, file: history.file, onFile: history.openFile, onScroll } } : {})}
            />
          ) : null}
        </View>
      </AppShell>
      {addingProject ? <AddProjectDialog onDismiss={() => setAddingProject(false)} onAdded={() => setAddingProject(false)} /> : null}
      {dialogs}
    </>
  );
}
