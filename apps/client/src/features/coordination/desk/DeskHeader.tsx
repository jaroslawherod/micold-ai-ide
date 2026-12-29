// The desk's part of the top bar (#2989 FR-006, 3069 FR-002, FR-005): the coordinator's name, its state
// in words, the views Chat, Board and Workers, and in the details panel its projects and what it and its
// new workers run on (#2811 FR-008, #2992 FR-013), and whether they fix failed checks unasked (#3072). One level down, at a worker or a view, the way back
// and what is shown. Where the desk has no right column, the count of what waits.
import React from "react";
import { View } from "react-native";
import type { ChildRow, CoordinatorView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useApi } from "../../../platform/api/ApiProvider";
import { useMayChange } from "../../../platform/api/useMayChange";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui/AppText";
import type { OverflowMenuItem } from "../../../ui/OverflowMenu";
import { useBarPart, type BarPart } from "../../platform/shell/barSlot";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { AutoFixSwitch } from "../AutoFixSwitch";
import { needsYouCounts } from "../child";
import { useModelLines } from "../CoordinatorModels";
import { coordinatorMark, projectLabel } from "../coordinatorCauseKey";
import type { CoordinatorTab } from "../useCoordinatorTab";
import { useSavedValue } from "../useSavedValue";
import { unfinishedWorkers, workerTitle } from "./derive";

export interface DeskBarInput {
  coordinator: CoordinatorView;
  /** The worker shown in the centre. */
  worker?: ChildRow;
  /** The title of the view shown in the chat's place. */
  view?: string;
  /** The view is "Needs you", whose own heading counts what waits. */
  onNeeds?: boolean;
  /** A phone: its "Needs you" view's bar has no needs-you count, which the view's own heading says. */
  phone?: boolean;
  /** Leaves the worker or the view. */
  onBack(): void;
  /** The shown tab; none on a phone, which has no tabs. */
  tab?: CoordinatorTab;
  onTab(tab: CoordinatorTab): void;
  /** Opens the "Needs you" view, where no right column shows it. */
  onOpenNeeds?(): void;
  /** Where there is room for the right column: whether it shows, and the press that changes that. */
  side?: { shown: boolean; toggle(): void };
  menu: readonly OverflowMenuItem[];
}

/** Publishes the desk's part; the desk alone does, whatever it shows. */
export function useDeskBar({ coordinator: c, worker, view, onNeeds = false, phone = false, onBack, tab, onTab, onOpenNeeds, side, menu }: DeskBarInput): void {
  const t = useT();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const workers = useSnapshot((s) => unfinishedWorkers(s.snapshot, c.id));
  const waiting = useSnapshot((s) => (onOpenNeeds ? (needsYouCounts(s.snapshot).get(c.id) ?? 0) : 0));
  const mayChange = useMayChange();
  const lines = useModelLines(c);
  const { orchestrator } = useApi();
  const autoFix = useSavedValue(`coordinator-auto-fix:${c.id}`, c.auto_fix ?? true, (on) => orchestrator.setCoordinatorAutoFix(c.id, on));
  const mark = coordinatorMark(c.runtime.state);
  const below: BarPart | null = worker
    ? {
        subject: worker.unit,
        back: { label: t("child.backTo", { name: c.name }), testID: "child-back", onPress: onBack },
        identity: { title: workerTitle(worker, tasks, projects), titleTestID: "worker-title" },
      }
    : view !== undefined
      ? { back: { label: t("desk.view.back"), testID: "desk-view-back", onPress: onBack }, identity: { title: view, titleTestID: "desk-view-title" } }
      : null;
  useBarPart("screen", {
    subject: c.id,
    identity: { title: c.name, titleTestID: "coordinator-name" },
    ...below,
    ...(side ? { side: { label: t(side.shown ? "desk.side.hide" : "desk.side.show"), onPress: side.toggle } } : {}),
    // A worker's state and details are its session's (contracts/bar-slot.md).
    ...(worker
      ? {}
      : {
          state: { glyph: mark.glyph, tone: mark.tone, label: t(mark.label), pulse: mark.pulse },
          stateTestID: "coordinator-state",
          overridesRun: c.runtime.state !== "running",
          details: (
            <View style={{ gap: spacing.xs }}>
              <AppText role="caption" tone="muted" testID="coordinator-projects">
                {c.projects.map((identity) => projectLabel(identity, projects)).join(", ")}
              </AppText>
              <AppText role="caption" tone="muted" testID="coordinator-choices">
                {lines.own}
              </AppText>
              <AppText role="caption" tone="muted" testID="coordinator-worker-choices-shown">
                {lines.workers}
              </AppText>
              <AutoFixSwitch
                label={t("coordinator.autoFix.label")}
                hint={t("coordinator.autoFix.hint")}
                value={autoFix.shown}
                disabled={autoFix.busy || !mayChange}
                {...(autoFix.failure ? { failure: t("settings.saveFailed", { reason: t(autoFix.failure) }) } : {})}
                onChange={autoFix.change}
              />
            </View>
          ),
        }),
    ...(tab
      ? {
          views: {
            kind: "tabs" as const,
            value: worker || view !== undefined ? "" : tab,
            ...(view !== undefined ? { elsewhere: view } : {}),
            options: [
              { id: "chat", label: t("needsYou.tabs.chat"), testID: "coordinator-tab-chat" },
              { id: "kanban", label: t("needsYou.tabs.board"), testID: "coordinator-tab-kanban" },
              { id: "children", label: t("needsYou.tabs.children"), testID: "coordinator-tab-children", ...(workers > 0 ? { count: workers } : {}) },
            ],
            onChange: (id: string) => onTab(id as CoordinatorTab),
          },
        }
      : {}),
    ...(waiting > 0 && onOpenNeeds && !(phone && onNeeds) ? { needs: { count: waiting, label: t("needsYou.badge", { count: waiting }), onPress: onOpenNeeds } } : {}),
    notes: mayChange ? [] : [{ testID: "coordinator-read-only", text: t("bar.readOnly"), label: t("coordinator.page.readOnly"), icon: "eye-outline", tone: "muted" as const }],
    menu,
    menuLabel: t("desk.menu", { name: c.name }),
    menuTestID: "desk-menu",
  });
}
