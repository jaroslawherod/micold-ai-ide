// The coordinator desk (#2989 US1, FR-001 to FR-005): the app's main screen, built around the coordinator
// its address names. The list is the shell's drawer; everything else is keyed by the coordinator, so a
// half-typed message never reaches another one. It waits for the first snapshot before it says anything.
import React, { useCallback, useEffect } from "react";
import { View } from "react-native";
import { ActivityIndicator } from "react-native-paper";
import { useRouter } from "expo-router";
import type { CoordinatorRow, CoordinatorView, SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useChangingState, useMayChange } from "../../../platform/api/useMayChange";
import { DESK_MIN_PANE, useLayout } from "../../../theme/layout";
import { EmptyState } from "../../../ui";
import { StatusBar } from "../../platform/navigation/StatusBar";
import { AppShell } from "../../platform/shell/AppShell";
import { useSessionActions } from "../../platform/shell/useSessionActions";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { NewCoordinatorDialog } from "../NewCoordinatorDialog";
import { useCoordinatorDrawer } from "./CoordinatorList";
import { DeskChat } from "./DeskChat";
import { DeskHeader } from "./DeskHeader";
import { createdHere, lastShown, rememberShown, resolveSelection } from "./selection";
import { useDeskAddress } from "./useDeskAddress";

export function Desk() {
  const t = useT();
  const router = useRouter();
  const { width, wide } = useLayout();
  const { id, drawer, pick, settle, openDrawer, closeDrawer } = useDeskAddress();
  const coordinators = useSnapshot((s) => (s.snapshot ? (s.snapshot.coordinators ?? NONE) : undefined));
  const mayChange = useMayChange();
  const [creating, setCreating] = useChangingState(false);
  const listed = coordinators?.some((c) => c.id === id) ?? false;
  const awaited = id !== undefined && !listed && createdHere.has(id);
  const shown = coordinators && !awaited ? resolveSelection(coordinators, id, lastShown()) : undefined;
  const coordinator = coordinators?.find((c) => c.id === shown);
  useEffect(() => {
    if (shown === undefined) return;
    createdHere.delete(shown);
    rememberShown(shown);
    if (shown !== id) settle(shown);
  }, [shown, id, settle]);
  // Leaving the narrow layout gives the modal drawer's entry up: the standard drawer shows instead.
  useEffect(() => {
    if (wide && drawer) closeDrawer();
  }, [wide, drawer, closeDrawer]);
  const openSession = useCallback((session: SessionId) => router.push({ pathname: "/sessions", params: { session } } as never), [router]);
  const { shell, dialogs } = useSessionActions({ onOpen: openSession, onCreated: openSession });
  const onNew = useCallback(() => setCreating(true), [setCreating]);
  const onCreated = useCallback(
    (row: CoordinatorRow) => {
      setCreating(false);
      createdHere.add(row.id);
      pick(row.id);
    },
    [pick, setCreating],
  );
  const list = useCoordinatorDrawer({
    selected: shown,
    onPick: pick,
    onNew,
    onAllSessions: () => router.push("/sessions" as never),
    maxWidth: width - DESK_MIN_PANE,
    modalOpen: drawer && !wide,
    onModalOpen: openDrawer,
    onModalClose: closeDrawer,
  });
  return (
    <>
      <AppShell {...shell} drawer={list}>
        <View testID="desk" style={{ flex: 1, minHeight: 0 }}>
          {coordinator ? (
            <Coordinator key={coordinator.id} coordinator={coordinator} />
          ) : coordinators && !awaited ? (
            <EmptyState testID="desk-empty" icon="account-tie-outline" title={t("desk.empty.title")} action={mayChange ? { label: t("coordinator.new.action"), icon: "plus", onPress: onNew } : undefined} />
          ) : (
            <View testID="desk-loading" style={{ flex: 1, justifyContent: "center" }}>
              <ActivityIndicator accessibilityLabel={t("desk.loading")} />
            </View>
          )}
        </View>
        <StatusBar open={undefined} onOpenSession={openSession} />
      </AppShell>
      {creating ? <NewCoordinatorDialog onDismiss={() => setCreating(false)} onDone={onCreated} /> : null}
      {dialogs}
    </>
  );
}

const NONE: CoordinatorView[] = [];

function Coordinator({ coordinator }: { coordinator: CoordinatorView }) {
  return (
    <>
      <DeskHeader coordinator={coordinator} />
      <DeskChat coordinator={coordinator} />
    </>
  );
}
