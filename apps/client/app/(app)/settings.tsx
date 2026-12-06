// The Settings page's route (2174 FR-013, research R6): `/settings?section=<id>`, its own address, so
// the browser's Back leaves it. Under the app's top app bar, whose Go to opens the quick switcher here
// too: a picked session opens on the home screen.
import React, { useCallback, useEffect, useRef, useState } from "react";
import { useLocalSearchParams, useRouter } from "expo-router";
import type { SessionId } from "@micold/protocol";
import { QuickSwitcher, useSwitcherShortcut } from "../../src/features/navigation/QuickSwitcher";
import { SettingsPage, sectionOf, type SettingsSectionId } from "../../src/features/settings/SettingsPage";
import { AppShell } from "../../src/features/shell/AppShell";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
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
  useSwitcherShortcut(showSwitcher);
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
  return (
    <>
      <AppShell onGoTo={showSwitcher}>
        <SettingsPage section={section} onSection={onSection} />
      </AppShell>
      <QuickSwitcher visible={switcher} onDismiss={() => setSwitcher(false)} onOpen={openSession} />
    </>
  );
}
