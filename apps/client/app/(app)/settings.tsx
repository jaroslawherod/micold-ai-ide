// The Settings page's route (2174 FR-013, research R6): `/settings?section=<id>`, its own address, so
// the browser's Back leaves it. Under the app's top app bar, whose Go to opens the quick switcher here
// too: a picked session opens on the home screen. Its navigation drawer is the home page's (#2232 FR-005):
// beside the content from 600 px, a modal drawer below.
import React, { useCallback, useEffect, useRef, useState } from "react";
import { useLocalSearchParams, useRouter } from "expo-router";
import type { SessionId } from "@micold/protocol";
import { useSessionHistory } from "../../src/features/navigation/history";
import { QuickSwitcher } from "../../src/features/navigation/QuickSwitcher";
import { SettingsPage, sectionOf, type SettingsSectionId } from "../../src/features/settings/SettingsPage";
import { NewSessionDialog } from "../../src/features/session/NewSessionDialog";
import { AppShell } from "../../src/features/shell/AppShell";
import { useShellDrawer } from "../../src/features/shell/useShellDrawer";
import { SnapshotProvider, useSnapshot } from "../../src/features/sidebar/SnapshotProvider";
import { usePickedWorktree } from "../../src/features/sidebar/sidebarState";
import { useTitle } from "../../src/i18n/useTitle";
import { useLayout } from "../../src/theme/layout";

export default function Settings() {
  return (
    <SnapshotProvider>
      <SettingsRoute />
    </SnapshotProvider>
  );
}

function SettingsRoute() {
  useTitle("settings.title");
  const router = useRouter();
  const { wide } = useLayout();
  const { section: raw } = useLocalSearchParams<{ section?: string }>();
  const section = raw ? sectionOf(raw) : undefined;
  const [switcher, setSwitcher] = useState(false);
  const showSwitcher = useCallback(() => setSwitcher(true), []);
  // Whether this page pushed the section's entry over the list's, so history's previous entry is the list.
  const pushed = useRef(false);
  // On the list, by any route (the browser's Back included), nothing is pushed over it any more: a
  // later wide pick replaces the list's own entry.
  useEffect(() => {
    if (section === undefined) pushed.current = false;
  }, [section]);
  const onSection = useCallback(
    (next: SettingsSectionId | undefined) => {
      if (next === undefined) {
        // Below 600 px: back to the list, the level the section was opened from. A section picked
        // while wide replaced the entry, so history's previous one may be another page.
        if (pushed.current && router.canGoBack()) router.back();
        else router.replace("/settings" as never);
        pushed.current = false;
        return;
      }
      // Wide, the list stays beside the content: a pick replaces the entry. Narrow, the section is a
      // level over the list, which Back returns to.
      const href = { pathname: "/settings", params: { section: next } } as never;
      if (wide) router.replace(href);
      else router.push(href);
      if (!wide) pushed.current = true;
    },
    [router, wide],
  );
  const openSession = useCallback((id: SessionId) => router.push({ pathname: "/", params: { session: id } } as never), [router]);
  const online = useSnapshot((s) => s.snapshot)?.daemons.some((d) => d.status === "online") ?? false;
  const [newSession, setNewSession] = useState(false);
  const picked = usePickedWorktree((s) => s.location);
  // The phone's modal drawer is a history entry, as on the home screen: the browser's Back closes it.
  const history = useSessionHistory("/settings");
  // A modal drawer left open by widening the window gives way to the standard one.
  useEffect(() => {
    if (wide && history.drawer) history.closeDrawer();
  }, [wide, history.drawer, history.closeDrawer]);
  const drawer = useShellDrawer({
    onList: false,
    open: undefined,
    view: "settings",
    online,
    onNewSession: () => {
      // From the modal drawer, the dialog replaces the drawer's entry only by closing it first.
      if (history.drawer) history.closeDrawer();
      setNewSession(true);
    },
    onOverview: () => router.push({ pathname: "/", params: {} } as never),
    onOpenSession: openSession,
    onOpenChanges: (row) => router.push({ pathname: "/", params: { changes: row.location.id } } as never),
    modalOpen: history.drawer && !wide,
    onModalOpen: history.openDrawer,
    onModalClose: history.closeDrawer,
  });
  return (
    <>
      <AppShell onGoTo={showSwitcher} drawer={drawer}>
        <SettingsPage section={section} onSection={onSection} />
      </AppShell>
      {newSession ? <NewSessionDialog visible preferredLocationId={picked} onDismiss={() => setNewSession(false)} onCreated={openSession} /> : null}
      <QuickSwitcher visible={switcher} onDismiss={() => setSwitcher(false)} onOpen={openSession} />
    </>
  );
}
