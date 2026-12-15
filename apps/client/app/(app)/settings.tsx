// The Settings page's route (2174 FR-013, research R6; #2277 FR-008, research R8): `/settings?section=<id>`,
// its own address, so the browser's Back leaves it. It fills the window: no app bar, no navigation
// drawer. Its back control returns to the page it was opened from, or to the home page when Settings
// was opened directly. A section picked in its index replaces the address's section, so Back still
// leaves Settings in one step. Its keyboard shortcuts work as on the other pages.
import React, { useCallback, useState } from "react";
import { useChangingState, useMayChange } from "../../src/api/useMayChange";
import { useLocalSearchParams, useRouter } from "expo-router";
import type { SessionId } from "@micold/protocol";
import { ShortcutSheet } from "../../src/components/ShortcutSheet";
import { QuickSwitcher } from "../../src/features/navigation/QuickSwitcher";
import { useShortcuts } from "../../src/features/navigation/shortcuts";
import { NewSessionHost } from "../../src/features/session/NewSessionHost";
import { SettingsPage, sectionOf, type SettingsSectionId } from "../../src/features/settings/SettingsPage";
import { SnapshotProvider, useSnapshot } from "../../src/features/sidebar/SnapshotProvider";
import { usePickedWorktree } from "../../src/features/sidebar/sidebarState";
import { useTitle } from "../../src/i18n/useTitle";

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
  const { section: raw } = useLocalSearchParams<{ section?: string }>();
  const section = raw ? sectionOf(raw) : undefined;
  const onSection = useCallback((next: SettingsSectionId) => router.replace({ pathname: "/settings", params: { section: next } } as never), [router]);
  const onBack = useCallback(() => {
    if (router.canGoBack()) router.back();
    else router.replace("/" as never);
  }, [router]);
  // The page's shortcuts stay without the app shell: "?" the sheet, the quick switcher, New session.
  const [sheet, setSheet] = useState(false);
  const [switcher, setSwitcher] = useState(false);
  const [newSession, setNewSession] = useChangingState(false);
  const mayChange = useMayChange();
  const online = useSnapshot((s) => s.snapshot)?.daemons.some((d) => d.status === "online") ?? false;
  const picked = usePickedWorktree((s) => s.location);
  useShortcuts({ sheet: () => setSheet(true), switcher: () => setSwitcher(true), newSession: mayChange && online ? () => setNewSession(true) : undefined });
  const openSession = useCallback((id: SessionId) => router.push({ pathname: "/", params: { session: id } } as never), [router]);
  return (
    <>
      <SettingsPage section={section} onSection={onSection} onBack={onBack} />
      <ShortcutSheet visible={sheet} onDismiss={() => setSheet(false)} />
      <QuickSwitcher visible={switcher} onDismiss={() => setSwitcher(false)} onOpen={openSession} />
      {newSession ? <NewSessionHost preferredLocationId={picked} onDismiss={() => setNewSession(false)} onCreated={openSession} /> : null}
    </>
  );
}
