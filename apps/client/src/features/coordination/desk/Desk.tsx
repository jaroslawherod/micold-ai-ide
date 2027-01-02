// The coordinator desk (#2989 US1, FR-001 to FR-005): the app's main screen, built around the coordinator
// its address names. The list is the shell's drawer; everything else is keyed by the coordinator, so a
// half-typed message never reaches another one. It waits for the first snapshot before it says anything.
import React, { useCallback, useEffect, useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { ActivityIndicator } from "react-native-paper";
import { useRouter } from "expo-router";
import type { ChildRow, CoordinatorRow, CoordinatorView, SessionId } from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";
import { useT } from "../../../i18n/IntlProvider";
import { useChangingState, useMayChange } from "../../../platform/api/useMayChange";
import { preferences, usePreferences } from "../../../platform/preferences";
import { DESK_MIN_PANE, DESK_SIDE_MIN_PANE, DESK_SIDE_WIDTH, DESK_WORKERS_MIN_HEIGHT, useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { EmptyState } from "../../../ui";
import { useNoDaemon } from "../../fleet/noDaemon";
import { NoDaemonNotice } from "../../fleet/NoDaemonNotice";
import { AppShell } from "../../platform/shell/AppShell";
import { RAIL_WIDTH } from "../../platform/shell/NavigationRail";
import { useSessionActions } from "../../platform/shell/useSessionActions";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { BoardPane } from "../BoardPane";
import { ChildrenPane } from "../ChildrenPane";
import { composerState } from "../coordinatorCauseKey";
import { NewCoordinatorDialog } from "../NewCoordinatorDialog";
import { useCoordinatorTab, type CoordinatorTab } from "../useCoordinatorTab";
import { useCoordinatorDrawer } from "./CoordinatorList";
import { CoordinatorSettings } from "../settings/CoordinatorSettings";
import { DeskChat } from "./DeskChat";
import { useDeskBar } from "./DeskHeader";
import { DeskNotifiers } from "./DeskNotifiers";
import { DeskSide } from "./DeskSide";
import { DeskView } from "./DeskView";
import { ItemArea } from "./ItemArea";
import { NeedsYou, type QuestionFocus } from "./NeedsYou";
import { ReadOnly } from "./ReadOnly";
import { StartFailure } from "./StartFailure";
import { StateView } from "../state/StateView";
import { QueueList } from "./QueueList";
import { createdHere, lastShown, rememberShown, resolveSelection } from "./selection";
import { useCoordinatorActions } from "./useCoordinatorActions";
import { DESK_VIEWS, useDeskAddress, type DeskAddress, type DeskViewId } from "./useDeskAddress";
import { WorkerActivity, WorkerActivityRow } from "./WorkerActivity";
import { WorkersSummary } from "./WorkersSummary";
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
    // From the phone's open drawer in its place, so that Back is the desk.
    onAllSessions: () => router[drawer ? "replace" : "push"]("/sessions" as never),
    maxWidth: width - DESK_MIN_PANE,
    modalOpen: drawer && !wide,
    onModalOpen: openDrawer,
    onModalClose: closeDrawer,
  });
  return (
    <>
      <DeskNotifiers shown={coordinator} onOpenSession={openSession} />
      <AppShell {...shell} drawer={list}>
        <View testID="desk" style={{ flex: 1, minHeight: 0 }}>
          <DeskNoDaemon coordinator={shown} />
          {coordinator ? (
            <Coordinator key={coordinator.id} coordinator={coordinator} address={address} />
          ) : coordinators && !awaited ? (
            <View style={{ flex: 1, justifyContent: "center" }}>
              <EmptyState
                testID="desk-empty"
                icon="account-tie-outline"
                title={t("desk.empty.title")}
                text={t("desk.empty.text")}
                action={mayChange ? { label: t("coordinator.new.action"), icon: "plus", testID: "desk-empty-new", onPress: onNew } : undefined}
              >
                <ReadOnly text="desk.empty.readOnly" />
              </EmptyState>
            </View>
          ) : (
            <View testID="desk-loading" style={{ flex: 1, justifyContent: "center" }}>
              <ActivityIndicator accessibilityLabel={t("desk.loading")} />
            </View>
          )}
        </View>
      </AppShell>
      {creating ? <NewCoordinatorDialog onDismiss={() => setCreating(false)} onDone={onCreated} /> : null}
      {dialogs}
    </>
  );
}

/**
 * Why nothing can run now, above whatever the desk shows (#3074). Nothing while the daemon of the shown
 * coordinator's state area is online: it takes no session of a person, but it does the desk's work (#3133).
 */
function DeskNoDaemon({ coordinator }: { coordinator?: string }) {
  const t = useT();
  const noDaemon = useNoDaemon();
  const works = useSnapshot((s) => coordinator !== undefined && !!s.snapshot?.projects.some((p) => p.coordinator === coordinator && s.snapshot!.daemons.some((d) => d.id === p.daemonId && d.status === "online")));
  return noDaemon && !works ? (
    <View style={{ paddingHorizontal: spacing.md, paddingTop: spacing.sm }}>
      <NoDaemonNotice t={t} state={noDaemon} />
    </View>
  ) : null;
}

const NONE: CoordinatorView[] = [];

/** The width the desk's pane has: the window less the drawer or the rail. */
function usePaneWidth(): number {
  const { width, wide } = useLayout();
  const collapsed = usePreferences((s) => s.drawerCollapsed);
  const drawer = usePreferences((s) => s.drawerWidth);
  return wide ? width - (collapsed ? RAIL_WIDTH : Math.min(drawer, width - DESK_MIN_PANE)) : width;
}

type Layout = "phone" | "compact" | "full";

/** Which views a layout has: the full desk shows them all at the side or in a tab but `state`, compact has tabs for two. */
const VIEWS: Record<Layout, readonly DeskViewId[]> = { phone: DESK_VIEWS.filter((v) => v !== "activity"), compact: ["needs", "queue", "state", "settings"], full: ["queue", "state", "settings"] };
const VIEW: Record<DeskViewId, { label: MessageId; icon: string }> = {
  needs: { label: "coordinator.page.needsYou", icon: "bell-outline" },
  board: { label: "needsYou.tabs.board", icon: "view-column-outline" },
  workers: { label: "needsYou.tabs.children", icon: "account-group-outline" },
  queue: { label: "desk.queue.title", icon: "format-list-numbered" },
  state: { label: "state.title", icon: "file-document-outline" },
  settings: { label: "coordinatorSettings.title", icon: "cog-outline" },
  activity: { label: "desk.activity.title", icon: "history" },
};

function useDeskLayout(paneWidth: number): Layout {
  const { wide } = useLayout();
  const full = paneWidth >= DESK_SIDE_MIN_PANE;
  return !wide ? "phone" : full ? "full" : "compact";
}

function Coordinator({ coordinator: c, address }: { coordinator: CoordinatorView; address: DeskAddress }) {
  const t = useT();
  const paneWidth = usePaneWidth();
  const layout = useDeskLayout(paneWidth);
  const full = layout === "full";
  const phone = layout === "phone";
  const [tab, setTab] = useCoordinatorTab(c.id);
  // The question to bring into view: beside the chat by a press here, in the view "needs" by the address.
  const [pressed, setPressed] = useState<QuestionFocus>();
  const forget = useCallback(() => setPressed(undefined), []);
  // By the height the centre gets from its parent, so that the row's own height cannot flip it.
  const [height, setHeight] = useState<number | undefined>(undefined);
  const low = height !== undefined && height < DESK_WORKERS_MIN_HEIGHT;
  const { question } = address;
  const addressed = useMemo(() => (question ? { question } : undefined), [question]);
  const actions = useCoordinatorActions(c);
  // The right column hides (3069 FR-202); the board and the Workers view, both as wide as the pane, start
  // without it and share a choice of their own. A layout without the column then serves what it held (FR-203).
  const sideHidden = usePreferences((s) => s.sideHidden);
  const wideSideShown = usePreferences((s) => s.wideSideShown);
  const worker = useSnapshot((s) => (address.worker ? s.snapshot?.children?.find((x) => x.unit === address.worker && x.coordinator === c.id) : undefined));
  const wideTab = !worker && tab !== "chat";
  const side = full && (wideTab ? wideSideShown : !sideHidden);
  const toggleSide = () => {
    // The column takes over what a view it stands for held (not one the full desk has too): that view does not
    // come back when the column is hidden again.
    if (!side && address.view && !VIEWS.full.includes(address.view)) address.dropView();
    const { setSideHidden, setWideSideShown } = preferences.getState();
    if (wideTab) setWideSideShown(!side);
    else setSideHidden(side);
  };
  // A press is for the column it was made beside: a column that comes back takes no keyboard.
  useEffect(() => {
    if (!side) forget();
  }, [side, forget]);
  // Offered only where there is something to undo.
  const resized = usePreferences((s) => s.sideWidth !== DESK_SIDE_WIDTH);
  const views = VIEWS[full && !side ? "compact" : layout];
  const view = views.find((v) => v === address.view);
  const openTab = (next: CoordinatorTab) => {
    if (worker || address.view) address.closeAll();
    setTab(next);
  };
  const { openView } = address;
  const openWorker = (child: ChildRow) => address.openWorker(child.unit, child.coordinator);
  const openBoard = () => (phone ? openView("board") : openTab("kanban"));
  const needs = <NeedsYou coordinator={c.id} focus={side ? pressed : view === "needs" ? addressed : undefined} onOpenBoard={openBoard} onOpenWorker={address.openWorker} />;
  // A worker's steps and actions over its session, where no column holds them; the session stays mounted under them.
  const activity = !!worker && !side && address.view === "activity";
  const queue = <QueueList coordinator={c.id} />;
  const board = <BoardPane coordinator={c.id} projects={c.projects} onOpenChild={openWorker} onCoordinatorSettings={() => openView("settings")} />;
  const workers = (
    <ChildrenPane
      coordinator={c.id}
      onOpenChild={openWorker}
      onOpenQuestion={(id) => (side ? setPressed({ question: id, used: forget }) : openView("needs", id))}
    />
  );
  // A phone has no tabs: what is not a view is the chat.
  const chat = !worker && !view && (phone || tab === "chat");
  const centre = worker ? (
    <>
      {side || activity ? null : <WorkerActivityRow worker={worker} onOpen={address.openActivity} />}
      <View style={{ flex: 1, minHeight: 0 }}>
        <View style={{ flex: 1, minHeight: 0, ...(activity ? ({ visibility: "hidden" } as object) : {}) }}>
          <WorkerTranscript key={worker.unit} worker={worker} />
        </View>
        {activity ? (
          <ScrollView testID="desk-activity" role="region" accessibilityLabel={t("desk.activity.title")} tabIndex={0} style={{ position: "absolute", top: 0, bottom: 0, start: 0, end: 0 }} contentContainerStyle={{ gap: spacing.lg, padding: spacing.md }}>
            <WorkerActivity key={worker.unit} worker={worker} />
          </ScrollView>
        ) : null}
      </View>
    </>
  ) : view === "state" ? (
    // Not in a `DeskView`: its list and its file scroll each on its own.
    <StateView coordinator={c.id} file={address.file} onOpen={address.openFile} onBack={address.closeFile} />
  ) : view ? (
    <DeskView key={view} title={t(VIEW[view].label)}>
      {{ needs, board, workers, queue, settings: <CoordinatorSettings coordinator={c} />, activity: null }[view]}
    </DeskView>
  ) : chat ? (
    <>
      {full ? null : (
        <>
          <ItemArea coordinator={c.id} onOpenAll={() => openView("needs")} onOpenBoard={openBoard} />
          {/* In very little height its room goes to the message box; the tab, or the phone's menu, opens the same list. */}
          {low ? null : <WorkersSummary coordinator={c.id} onOpen={() => (phone ? openView("workers") : openTab("children"))} />}
        </>
      )}
      <DeskChat coordinator={c} tight={!full} actions={actions} />
    </>
  ) : (
    <ScrollView
      // Scrolling to a focused control leaves room for its ring (R-COLOR-5).
      style={{ flex: 1, minHeight: 0, ...({ scrollPaddingBlock: spacing.xs } as object) }}
      testID="coordinator-tab-body"
      contentContainerStyle={{ padding: spacing.md }}
    >
      {tab === "children" ? workers : board}
    </ScrollView>
  );
  useDeskBar({
    coordinator: c,
    ...(worker ? { worker } : {}),
    ...(view ? { view: t(VIEW[view].label), onNeeds: view === "needs" } : {}),
    phone,
    onBack: activity ? address.closeView : worker ? address.closeWorker : address.closeView,
    activity,
    ...(phone ? {} : { tab }),
    onTab: openTab,
    onSettings: () => openView("settings"),
    // A worker's column holds no questions, so its bar counts them; with the column shown they are one level up.
    ...(side && !worker ? {} : { onOpenNeeds: side ? () => openTab("chat") : () => openView("needs") }),
    ...(full ? { side: { shown: side, toggle: toggleSide } } : {}),
    menu: [...views.map((v) => ({ id: `desk-open-${v}`, label: t(VIEW[v].label), icon: VIEW[v].icon, onPress: () => openView(v) })),
      ...(side && resized ? [{ id: "desk-side-reset", label: t("desk.side.reset"), icon: "arrow-collapse-horizontal", onPress: () => preferences.getState().setSideWidth(DESK_SIDE_WIDTH) }] : []),
      ...actions.items,
    ],
  });
  // The chat says a refused start beside its own Start.
  const failure = chat && !composerState(c.runtime).enabled ? null : actions.failure;
  return (
    <>
      {failure ? (
        <View style={{ paddingHorizontal: spacing.md, paddingTop: spacing.sm }}>
          <StartFailure failure={failure} />
        </View>
      ) : null}
      <View style={{ flex: 1, minHeight: 0, flexDirection: "row" }}>
        <View testID="desk-centre" onLayout={(e) => setHeight(e.nativeEvent.layout.height)} style={{ flex: 1, minWidth: 0, minHeight: 0 }}>
          {centre}
        </View>
        {side ? (
          <DeskSide maxWidth={paneWidth - DESK_MIN_PANE} label={t(worker ? "desk.side.worker" : "desk.side")}>
            {worker ? <WorkerActivity key={worker.unit} worker={worker} /> : needs}
          </DeskSide>
        ) : null}
      </View>
      {actions.dialogs}
    </>
  );
}
