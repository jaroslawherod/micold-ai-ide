// The navigation drawer's contents for a page that shows it (2174 FR-021, #2232 FR-005): the New session
// FAB, the way to the coordinators (#2989), the Overview destination with the tree's filter, the sidebar and
// the status at its foot (3069 FR-207). The home page and Settings build it here, so the drawer behaves the
// same on both.
import React, { useState } from "react";
import type { LocationId, SessionId } from "@micold/protocol";
import { View } from "react-native";
import { Badge, Drawer } from "react-native-paper";
import { useRouter } from "expo-router";
import { needsYouCounts } from "../../coordination/child";
import { windowDesk } from "../../coordination/desk/address";
import { DeskStatus, DeskStatusMark, useDeskStatus } from "../../coordination/desk/DeskStatus";
import { NewSessionFab } from "./NewSessionFab";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import { useT } from "../../../i18n/IntlProvider";
import type { LocationRowModel } from "../sidebar/store";
import { Sidebar, SidebarFilter } from "../sidebar/Sidebar";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import type { ShellDrawer } from "./AppShell";

export interface ShellDrawerInput {
  /** The Overview destination is the page's view (it is not on Settings). */
  onList: boolean;
  /** The open session, marked in the tree. */
  open: SessionId | undefined;
  /** What the content pane shows (`ShellDrawer.view`). */
  view: string;
  /** Why New session cannot be used now; undefined while a daemon is online. */
  noDaemon: string | undefined;
  onNewSession(): void;
  onOverview(): void;
  onOpenSession(id: SessionId): void;
  onOpenChanges(row: LocationRowModel): void;
  /** Opens a worktree's Runs screen from its row's count (#1956). */
  onOpenRuns(id: LocationId): void;
  /** The phone's modal drawer: whether it is open, and its controls. */
  modalOpen: boolean;
  onModalOpen(): void;
  onModalClose(): void;
}

export function useShellDrawer(input: ShellDrawerInput): ShellDrawer {
  const t = useT();
  const router = useRouter();
  // The way back to the coordinator desk (#2989 FR-013), on this window's coordinator.
  const toDesk = () => router.push(windowDesk() as never);
  // The sidebar tree's filter (2174 FR-020): its box is in the drawer's header, which stays while the tree scrolls.
  const [filter, setFilter] = useState("");
  const status = useDeskStatus();
  // What waits for the user on the coordinators, counted on the way to them.
  const waiting = useSnapshot((s) => [...needsYouCounts(s.snapshot).values()].reduce((a, b) => a + b, 0));
  const needs = waiting > 0 ? { count: waiting, label: t("needsYou.badge", { count: waiting }) } : undefined;
  // A viewer has no New session entry point (#1736 FR-004): the FAB is not mounted.
  const fab = (variant: "extended" | "icon") => (
    <WhenMayChange>
      <NewSessionFab
        variant={variant}
        label={t("session.new.action")}
        onPress={input.onNewSession}
        {...(input.noDaemon === undefined ? {} : { disabledReason: input.noDaemon })}
      />
    </WhenMayChange>
  );
  return {
    fab: fab("extended"),
    railFab: fab("icon"),
    railFoot: <DeskStatusMark status={status} />,
    footer: <DeskStatus status={status} />,
    destinations: [
      { id: "coordinators", icon: "account-tie-outline", label: t("coordinator.section.title"), ...(needs ? { badge: needs } : {}), onPress: toDesk },
      { id: "overview", icon: "view-dashboard-outline", label: t("overview.title"), selected: input.onList, onPress: input.onOverview },
    ],
    header: (
      <>
        <Drawer.Item
          testID="coordinators-destination"
          icon="account-tie-outline"
          label={t("coordinator.section.title")}
          accessibilityLabel={needs ? `${t("coordinator.section.title")}, ${needs.label}` : t("coordinator.section.title")}
          right={needs ? () => <Badge testID="coordinators-badge">{needs.count}</Badge> : undefined}
          onPress={toDesk}
          style={{ marginHorizontal: 0 }}
        />
        <Drawer.Item
          testID="overview-destination"
          icon="view-dashboard-outline"
          label={t("overview.title")}
          accessibilityLabel={t("overview.title")}
          active={input.onList}
          onPress={input.onOverview}
          style={{ marginHorizontal: 0 }}
        />
        <SidebarFilter value={filter} onChange={setFilter} />
      </>
    ),
    body: (
      <View testID="sidebar-pane">
        <Sidebar onOpenSession={input.onOpenSession} open={input.open} onOpenChanges={input.onOpenChanges} onOpenRuns={input.onOpenRuns} filter={filter} />
      </View>
    ),
    modalOpen: input.modalOpen,
    onModalOpen: input.onModalOpen,
    onModalClose: input.onModalClose,
    view: input.view,
    waits: waiting > 0,
  };
}
