// The coordinator desk (#2989 US1, FR-001 to FR-005): the app's main screen, built around the coordinator
// its address names. The list is the shell's drawer; everything else is keyed by the coordinator, so a
// half-typed message never reaches another one. It waits for the first snapshot before it says anything.
import React, { useCallback, useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { ActivityIndicator, useTheme } from "react-native-paper";
import { useRouter } from "expo-router";
import type { ChildRow, CoordinatorRow, CoordinatorView, SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useChangingState, useMayChange } from "../../../platform/api/useMayChange";
import { usePreferences } from "../../../platform/preferences";
import { DESK_MIN_PANE, DESK_SIDE_MIN_PANE, DESK_SIDE_WIDTH, useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { EmptyState } from "../../../ui";
import { StatusBar } from "../../platform/navigation/StatusBar";
import { AppShell } from "../../platform/shell/AppShell";
import { RAIL_WIDTH } from "../../platform/shell/NavigationRail";
import { useSessionActions } from "../../platform/shell/useSessionActions";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { BoardPane } from "../BoardPane";
import { ChildrenPane } from "../ChildrenPane";
import { NewCoordinatorDialog } from "../NewCoordinatorDialog";
import { QuestionNotifier } from "../QuestionNotifier";
import { useCoordinatorTab, type CoordinatorTab } from "../useCoordinatorTab";
import { useCoordinatorDrawer } from "./CoordinatorList";
import { DeskChat } from "./DeskChat";
import { DeskHeader } from "./DeskHeader";
import { NeedsYou, type QuestionFocus } from "./NeedsYou";
import { QueueList } from "./QueueList";
import { createdHere, lastShown, rememberShown, resolveSelection } from "./selection";
import { useCoordinatorActions } from "./useCoordinatorActions";
import { useDeskAddress, type DeskAddress } from "./useDeskAddress";
import { WorkerList } from "./WorkerList";
import { WorkerTranscript } from "./WorkerTranscript";

export function Desk() {
  const t = useT();
  const router = useRouter();
  const { width, wide } = useLayout();
  const address = useDeskAddress();
  const { id, drawer, pick, settle, openDrawer, closeDrawer } = address;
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
      <QuestionNotifier />
      <AppShell {...shell} drawer={list}>
        <View testID="desk" style={{ flex: 1, minHeight: 0 }}>
          {coordinator ? (
            <Coordinator key={coordinator.id} coordinator={coordinator} address={address} />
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

/** The width the desk's pane has: the window less the drawer or the rail. */
function usePaneWidth(): number {
  const { width, wide } = useLayout();
  const collapsed = usePreferences((s) => s.drawerCollapsed);
  const drawer = usePreferences((s) => s.drawerWidth);
  return wide ? width - (collapsed ? RAIL_WIDTH : Math.min(drawer, width - DESK_MIN_PANE)) : width;
}

function Coordinator({ coordinator: c, address }: { coordinator: CoordinatorView; address: DeskAddress }) {
  const t = useT();
  const { colors } = useTheme();
  const full = usePaneWidth() >= DESK_SIDE_MIN_PANE;
  const [tab, setTab] = useCoordinatorTab(c.id);
  const [focus, setFocus] = useState<QuestionFocus>();
  const actions = useCoordinatorActions(c);
  const worker = useSnapshot((s) => (address.worker ? s.snapshot?.children?.find((x) => x.unit === address.worker && x.coordinator === c.id) : undefined));
  const openTab = (next: CoordinatorTab) => {
    if (worker) address.closeWorker();
    setTab(next);
  };
  const openWorker = (child: ChildRow) => address.openWorker(child.unit);
  const centre = worker ? (
    <WorkerTranscript key={worker.unit} worker={worker} coordinator={c.name} onBack={address.closeWorker} />
  ) : tab === "chat" ? (
    <DeskChat coordinator={c} />
  ) : (
    <ScrollView style={{ flex: 1, minHeight: 0 }} testID="coordinator-tab-body" contentContainerStyle={{ padding: spacing.md }}>
      {tab === "children" ? (
        <ChildrenPane coordinator={c.id} onOpenChild={openWorker} onOpenQuestion={(question) => setFocus({ question })} />
      ) : (
        <BoardPane coordinator={c.id} projects={c.projects} onOpenChild={openWorker} />
      )}
    </ScrollView>
  );
  return (
    <>
      <DeskHeader coordinator={c} tab={tab} onTab={openTab} menu={actions.items} failure={actions.failure} />
      <View style={{ flex: 1, minHeight: 0, flexDirection: "row" }}>
        <View style={{ flex: 1, minWidth: 0, minHeight: 0 }}>{centre}</View>
        {full ? (
          <ScrollView
            testID="desk-side"
            role="region"
            accessibilityLabel={t("desk.side")}
            tabIndex={0}
            style={{ flexGrow: 0, flexShrink: 0, width: DESK_SIDE_WIDTH, borderStartWidth: 1, borderColor: colors.outlineVariant }}
            contentContainerStyle={{ gap: spacing.lg, padding: spacing.md }}
          >
            <NeedsYou coordinator={c.id} focus={focus} onOpenBoard={() => openTab("kanban")} />
            <WorkerList coordinator={c.id} onOpen={address.openWorker} />
            <QueueList coordinator={c.id} />
          </ScrollView>
        ) : null}
      </View>
      {actions.dialogs}
    </>
  );
}
