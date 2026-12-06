// Home (US2, US3): the sidebar beside the Overview from 600 px, stacked above it below, under the
// app's top app bar (2174 FR-007), whose navigation icon hides and shows the sidebar (T062).
import React, { useCallback, useEffect, useRef, useState } from "react";
import type { Location, Project, SessionId } from "@micold/protocol";
import { ScrollView, View, type NativeScrollEvent, type NativeSyntheticEvent } from "react-native";
import { Button } from "react-native-paper";
import { useSessionHistory } from "../../src/features/navigation/history";
import { neighbourSession } from "../../src/features/navigation/matches";
import { QuickSwitcher, useSessionStepShortcut, useSwitcherShortcut } from "../../src/features/navigation/QuickSwitcher";
import { StatusBar } from "../../src/features/navigation/StatusBar";
import { ChangesView } from "../../src/features/changes/ChangesView";
import { AddProjectDialog } from "../../src/features/projects/AddProjectDialog";
import { NewSessionDialog } from "../../src/features/session/NewSessionDialog";
import { Overview } from "../../src/features/overview/Overview";
import { SessionContent } from "../../src/features/session/SessionContent";
import { AppShell } from "../../src/features/shell/AppShell";
import type { LocationRowModel } from "../../src/features/sidebar/store";
import { Sidebar } from "../../src/features/sidebar/Sidebar";
import { SnapshotProvider, useSnapshot } from "../../src/features/sidebar/SnapshotProvider";
import { useT } from "../../src/i18n/IntlProvider";
import { useTitle } from "../../src/i18n/useTitle";
import { usePreferences } from "../../src/platform/preferences";
import { SIDEBAR_WIDTH, useLayout } from "../../src/theme/layout";
import { spacing } from "../../src/theme/tokens.generated";

export default function Index() {
  return (
    <SnapshotProvider>
      <Home />
    </SnapshotProvider>
  );
}

/** The least height an open session gets before its pane scrolls as a whole: a terminal's 320 px
 * minimum and its frame, the session header, the breadcrumb and the Overview link, in px. */
const MIN_SESSION_HEIGHT = 600;

function Home() {
  const t = useT();
  const { width: windowWidth, wide } = useLayout();
  const sidebarShown = !usePreferences((s) => s.drawerCollapsed);
  const sidebarWidth = wide && sidebarShown ? SIDEBAR_WIDTH : 0;
  const width = windowWidth - sidebarWidth;
  useTitle("app.title");
  const history = useSessionHistory();
  const setOpen = history.go;
  // The location whose Changes view fills the content pane (#2098); opening a session replaces it.
  const [changesOf, setChangesOf] = useState<{ project: Project; location: Location } | undefined>(undefined);
  // Any way of opening or leaving a session (sidebar, switcher, shortcut, history, URL) replaces the Changes view.
  useEffect(() => {
    setChangesOf(undefined);
  }, [history.open]);
  const openChanges = useCallback((row: LocationRowModel) => setChangesOf({ project: row.project, location: row.location }), []);
  const snapshot = useSnapshot((s) => s.snapshot);
  // A session named by the URL or history that is gone (or never was) shows the Overview (T087).
  const open = history.open && (!snapshot || snapshot.sessions.some((s) => s.id === history.open)) ? history.open : undefined;
  // Only a session the snapshot listed and then dropped has ended: a new one may not be listed yet.
  const listed = useRef(new Set<SessionId>());
  for (const s of snapshot?.sessions ?? []) listed.current.add(s.id);
  const gone = history.open !== undefined && open === undefined && listed.current.has(history.open);
  // Its entry is replaced, so Back skips a session that has ended.
  useEffect(() => {
    if (gone) history.replace(undefined);
  }, [gone, history.replace]);
  const step = useCallback(
    (by: 1 | -1) => {
      const next = snapshot ? neighbourSession(snapshot, open, by) : undefined;
      if (next) setOpen(next);
    },
    [snapshot, open, setOpen],
  );
  useSessionStepShortcut(step);
  // The session pane's height as laid out, for its least height below (wide layout).
  const [paneHeight, setPaneHeight] = useState(0);
  const [switcher, setSwitcher] = useState(false);
  // The Overview's empty state offers these two (2174 T007).
  const [overviewDialog, setOverviewDialog] = useState<"session" | "add-project" | null>(null);
  const closeOverviewDialog = useCallback(() => setOverviewDialog(null), []);
  const showSwitcher = useCallback(() => setSwitcher(true), []);
  useSwitcherShortcut(showSwitcher);
  const openSession = useCallback(
    (id: SessionId) => {
      setChangesOf(undefined);
      setOverviewDialog(null);
      setOpen(id);
    },
    [setOpen],
  );
  // Content scrolled under the top app bar gives it the scrolled-under tone (FR-041).
  const [scrolled, setScrolled] = useState(false);
  const onScroll = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => setScrolled(e.nativeEvent.contentOffset.y > 0), []);
  // Opening a session, or closing it, replaces the scrolling view: the new one starts at its top.
  useEffect(() => setScrolled(false), [open]);
  const pad = spacing.lg;
  const sidebar = !sidebarShown ? null : (
    <View testID="sidebar-pane" style={wide ? { width: SIDEBAR_WIDTH, flexShrink: 0 } : { alignSelf: "stretch" }}>
      <Sidebar onOpenSession={openSession} open={open} onOpenChanges={openChanges} />
    </View>
  );
  const overview = (estimatedWidth: number) => (
    <View testID="overview-pane" style={{ flex: wide ? 1 : undefined, minWidth: 0, padding: pad }}>
      {changesOf ? (
        <ChangesView project={changesOf.project} location={changesOf.location} width={estimatedWidth} onClose={() => setChangesOf(undefined)} />
      ) : open ? (
        <View style={{ flex: 1, minHeight: 0, gap: spacing.md }}>
          <Button mode="text" compact onPress={() => setOpen(undefined)} accessibilityLabel={t("overview.title")} style={{ alignSelf: "flex-start" }}>
            {t("overview.title")}
          </Button>
          <SessionContent sessionId={open} wide={wide} focus={!history.fromHistory} onEnded={() => history.replace(undefined)} onOpenSession={openSession} />
        </View>
      ) : (
        <Overview
          wide={wide}
          estimatedWidth={estimatedWidth}
          onOpenSession={openSession}
          onOpenChanges={openChanges}
          onAddProject={() => setOverviewDialog("add-project")}
          onNewSession={() => setOverviewDialog("session")}
        />
      )}
    </View>
  );
  return (
    <>
      <AppShell onGoTo={showSwitcher} scrolled={scrolled}>
        {wide ? (
          <>
            <View testID="home-body" style={{ flex: 1, flexDirection: "row" }}>
              {sidebar ? <ScrollView style={{ width: SIDEBAR_WIDTH, flexGrow: 0 }}>{sidebar}</ScrollView> : null}
              {/* An open session fills the pane and scrolls inside it, its composer pinned below (2174
                  FR-027). Anything else scrolls as a whole: focusable so the keyboard can scroll it
                  whatever it shows (axe scrollable-region-focusable). */}
              {open && !changesOf ? (
                // Below MIN_SESSION_HEIGHT (a short window) the session pane scrolls as a whole, so a
                // terminal's minimum height or the composer is never cut off (Review A M1b F3).
                <ScrollView
                  testID="session-scroll"
                  style={{ flex: 1 }}
                  onLayout={(e) => setPaneHeight(e.nativeEvent.layout.height)}
                  onScroll={onScroll}
                  scrollEventThrottle={16}
                  contentContainerStyle={paneHeight > 0 ? { height: Math.max(paneHeight, MIN_SESSION_HEIGHT) } : { flexGrow: 1 }}
                >
                  {overview(width - 2 * pad)}
                </ScrollView>
              ) : (
                <ScrollView focusable accessibilityLabel={t("overview.title")} style={{ flex: 1 }} onScroll={onScroll} scrollEventThrottle={16}>
                  {overview(width - 2 * pad)}
                </ScrollView>
              )}
            </View>
          </>
        ) : (
          <ScrollView testID="home-scroll" style={{ flex: 1 }} onScroll={onScroll} scrollEventThrottle={16}>
            <View testID="home-body" style={{ flexDirection: "column" }}>
              {sidebar}
              {overview(width - 2 * pad)}
            </View>
          </ScrollView>
        )}
        <StatusBar open={open} onOpenSession={openSession} />
      </AppShell>
      {overviewDialog === "session" ? <NewSessionDialog visible onDismiss={closeOverviewDialog} onCreated={openSession} /> : null}
      {overviewDialog === "add-project" ? <AddProjectDialog onDismiss={closeOverviewDialog} onAdded={closeOverviewDialog} /> : null}
      <QuickSwitcher visible={switcher} onDismiss={() => setSwitcher(false)} onOpen={setOpen} />
    </>
  );
}
