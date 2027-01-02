// A coordinator's boards (#2814 US2, FR-050 to FR-054): one per project it has selected, a column per
// phase with `n/limit`. Side by side they scroll in the pane; on a phone one column shows at a time
// behind a selector with the counts. The feed carries every change: nothing here reads on a timer.
import React, { useState } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import type { ChildRow, SettingInForce, TaskRow } from "@micold/protocol";
import { useChangingState, useMayChange } from "../../platform/api/useMayChange";
import { EmptyState } from "../../ui/EmptyState";
import { BoardColumn } from "./BoardColumn";
import { AppText } from "../../ui/AppText";
import { IconAction } from "../../ui/IconAction";
import type { MessageId } from "../../i18n/catalog";
import { ChoiceGroup } from "../../ui/ChoiceGroup";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { approvalFor, boardOf, boardProjects, PHASE_KEY, reachedCap, type BoardColumnView, type ColumnId } from "./board";
import { BoardItem } from "./BoardItem";
import { Mark } from "./Mark";
import { PlanDialog } from "./PlanDialog";
import { projectLabel } from "./coordinatorCauseKey";
import { DecisionDialog, type DecisionAsk } from "./DecisionDialog";
import { RunFirstDialog } from "./RunFirstDialog";
import { TaskSettings } from "./settings/TaskSettings";
import { StepsDialog } from "./TaskSteps";
import { useOlder } from "./useOlder";
import { useWorkerRestarts, type WorkerRestarts } from "./useWorkerRestarts";

export interface BoardPaneProps {
  coordinator: string;
  /** The registry identities the coordinator has selected. */
  projects: readonly string[];
  onOpenChild(child: ChildRow): void;
  /** Opens the coordinator's settings, where a task's overrides have their defaults. */
  onCoordinatorSettings?(): void;
}

interface Deciding {
  task: TaskRow;
  ask: DecisionAsk;
}

/** The header's line: one row where it fits, wrapped on a phone. */
const HEADER = { flexDirection: "row", flexWrap: "wrap", alignItems: "center", columnGap: spacing.md, rowGap: spacing.xs } as const;

/** The short words beside the mark for where "without approval" comes from; the project where none is named. */
const BOARD_SOURCE: Partial<Record<SettingInForce["source"]["level"], MessageId>> = {
  coordinator: "board.source.coordinator",
  installation: "board.source.installation",
};

export function BoardPane({ coordinator, projects, onOpenChild, onCoordinatorSettings }: BoardPaneProps) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  // Held here, not by the item: an item that changes its column is drawn anew, the dialog stays.
  const [deciding, setDeciding] = useChangingState<Deciding | null>(null);
  const [first, setFirst] = useChangingState<TaskRow | null>(null);
  const [planOf, setPlanOf] = useState<TaskRow | null>(null);
  const [stepsOf, setStepsOf] = useState<string | null>(null);
  const [settingsOf, setSettingsOf] = useState<string | null>(null);
  const restarts = useWorkerRestarts();
  const shownProjects = boardProjects(snapshot, coordinator, projects);
  const title = (
    <View style={{ flexDirection: "row", alignItems: "center" }}>
      <AppText role="heading" level={2}>
        {t("board.title")}
      </AppText>
      {/* The explanation: on hover and focus, and kept by a press for touch. */}
      <IconAction icon="information-outline" label={t("board.hint")} tipOnPress onPress={() => {}} testID="board-about" />
    </View>
  );
  return (
    <View testID="coordinator-board" role="region" accessibilityLabel={t("board.title")} style={{ gap: spacing.md }}>
      {/* With one project the title shares its line; else it has its own, so no project reads as part of it. */}
      {shownProjects.length !== 1 ? <View style={HEADER}>{title}</View> : null}
      {shownProjects.map((project) => (
        <ProjectBoardView key={project} lead={shownProjects.length === 1 ? title : null} project={project} coordinator={coordinator} onOpenChild={onOpenChild} onDecide={(task, ask) => setDeciding({ task, ask })} onRunFirst={setFirst} onPlan={setPlanOf} onSteps={setStepsOf} onSettings={setSettingsOf} restarts={restarts} />
      ))}
      {deciding ? <DecisionDialog task={deciding.task} ask={deciding.ask} onDismiss={() => setDeciding(null)} /> : null}
      {first ? <RunFirstDialog task={first} onDismiss={() => setFirst(null)} /> : null}
      {planOf ? <PlanDialog task={planOf} onDismiss={() => setPlanOf(null)} /> : null}
      {stepsOf ? <StepsDialog task={stepsOf} onDismiss={() => setStepsOf(null)} /> : null}
      {settingsOf ? <TaskSettings task={settingsOf} onClose={() => setSettingsOf(null)} {...(onCoordinatorSettings ? { onCoordinatorSettings } : {})} /> : null}
    </View>
  );
}

interface ProjectBoardViewProps extends Pick<BoardPaneProps, "coordinator" | "onOpenChild"> {
  project: string;
  onDecide(task: TaskRow, ask: DecisionAsk): void;
  onRunFirst(task: TaskRow): void;
  onSettings(task: string): void;
  onPlan(task: TaskRow): void;
  onSteps(task: string): void;
  restarts: WorkerRestarts;
  /** What leads the project's header line: the board's title, on the first project's. */
  lead: React.ReactNode;
}

function ProjectBoardView({ project, coordinator, onOpenChild, onDecide, onRunFirst, onPlan, onSteps, onSettings, restarts, lead }: ProjectBoardViewProps) {
  const t = useT();
  const mayChange = useMayChange();
  const snapshot = useSnapshot((s) => s.snapshot);
  const phone = useWindowDimensions().width < 600;
  const [shown, setShown] = useState<ColumnId>("todo");
  const name = projectLabel(project, snapshot?.projects);
  const columns = boardOf(snapshot, project, coordinator);
  // The card whose menu is open, and where it was drawn when the menu opened (#3414): it stays there, so
  // that the menu does not go with it. Its column's counts say where the task is.
  const [held, setHeld] = useState<{ task: string; column: ColumnId; index: number } | null>(null);
  const moved = held ? columns.flatMap((c) => c.items.map((task) => ({ task, column: c.id }))).find((x) => x.task.id === held.task && x.column !== held.column) : undefined;
  const itemsOf = (c: BoardColumnView) => {
    if (!moved) return c.items;
    const items = c.items.filter((task) => task.id !== moved.task.id);
    return c.id === held!.column ? [...items.slice(0, held!.index), moved.task, ...items.slice(held!.index)] : items;
  };
  const onMenu = (task: string, open: boolean) => {
    if (!open) return setHeld((h) => (h?.task === task ? null : h));
    const column = columns.find((c) => c.items.some((x) => x.id === task));
    if (column) setHeld({ task, column: column.id, index: column.items.findIndex((x) => x.id === task) });
  };
  const board = snapshot?.projectBoards?.find((b) => b.project === project);
  const cap = reachedCap(snapshot, board);
  const approval = approvalFor(snapshot, coordinator, project);
  // A project's ended tasks are of any coordinator.
  const everyone = (snapshot?.coordinators ?? []).map((c) => c.id);
  const ended = useOlder(columns.find((c) => c.id === "done")!.items, board?.older_done ?? 0, everyone, `board-${project}-done-older`);
  const countOf = (c: BoardColumnView) => (c.id === "done" ? ended.total : c.count);
  const id = `board-${project}`;
  const column = (c: BoardColumnView) => {
    const title = t(PHASE_KEY[c.id]);
    return (
      <BoardColumn
        key={c.id}
        testID={`${id}-${c.id}`}
        title={title}
        label={t("board.columnOf", { phase: title, project: name })}
        count={countOf(c)}
        limit={c.limit}
        paused={c.paused}
        released={c.released}
        onHold={c.onHold}
        mark={c.mark}
        // On a phone the selector opened it already.
        foldable={c.id === "done" && !phone}
        wide={phone}
      >
        {(c.id === "done" ? itemsOf(c).slice(0, ended.shown.length) : itemsOf(c)).map((task) => (
          <BoardItem key={task.id} task={task} coordinator={coordinator} onOpenChild={onOpenChild} onDecide={onDecide} onRunFirst={onRunFirst} onPlan={onPlan} onSteps={onSteps} onMenu={onMenu} movedTo={moved?.task.id === task.id ? t(PHASE_KEY[moved.column]) : undefined} onSettings={onSettings} restart={restarts.of(task.id)} onRestart={restarts.restart} />
        ))}
        {c.id === "done" ? ended.control : null}
      </BoardColumn>
    );
  };
  const counts = (c: BoardColumnView) => (c.limit === undefined ? t("board.count", { count: countOf(c) }) : t("board.countOfLimit", { count: countOf(c), limit: c.limit }));
  return (
    <View testID={id} style={{ gap: spacing.sm }}>
      <View testID={`${id}-header`} style={HEADER}>
        {lead}
        <View style={{ flexShrink: 1, minWidth: 0 }}>
          <AppText role="bodyStrong" accessibilityRole="header" level={3}>
            {name}
          </AppText>
        </View>
        {board && approval.in_force === "not_required" ? (
          <View style={HEADER}>
            <Mark testID={`${id}-unapproved`} icon="shield-off-outline" text={t("board.mergesWithoutApproval")} />
            <AppText role="caption" tone="muted" testID={`${id}-unapproved-source`}>
              {t(BOARD_SOURCE[approval.source.level] ?? "board.source.project")}
            </AppText>
          </View>
        ) : null}
      </View>
      {cap ? (
        <AppText role="caption" tone="muted" testID={`${id}-cap`}>
          {t("board.capReached", cap)}
        </AppText>
      ) : null}
      {columns.every((c) => c.items.length === 0) && ended.total === 0 ? (
        <EmptyState testID={`${id}-empty`} icon="clipboard-text-outline" title={t("board.empty")} text={t(mayChange ? "board.emptyHint" : "board.emptyHint.viewer")} />
      ) : null}
      {phone ? (
        <>
          <ChoiceGroup<ColumnId>
            label={t("board.phases", { project: name })}
            value={shown}
            options={columns.map((c) => ({ value: c.id, label: t("board.phaseOption", { phase: t(PHASE_KEY[c.id]), count: counts(c) }) }))}
            onChange={setShown}
            testID={`${id}-phases`}
            optionTestIDPrefix={`${id}-show-`}
          />
          {columns.filter((c) => c.id === shown).map(column)}
        </>
      ) : (
        // Scrolled with the arrow keys once focused: a column without a control is reachable too.
        <ScrollView horizontal tabIndex={0} accessibilityLabel={t("board.columns", { project: name })} role="group" testID={`${id}-columns`} contentContainerStyle={{ gap: spacing.sm, width: "100%" }}>
          {columns.map(column)}
        </ScrollView>
      )}
    </View>
  );
}
