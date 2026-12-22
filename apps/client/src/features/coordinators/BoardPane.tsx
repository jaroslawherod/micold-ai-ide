// A coordinator's boards (#2814 US2, FR-050 to FR-054): one per project it has selected, a column per
// phase with `n/limit`. Side by side they scroll in the pane; on a phone one column shows at a time
// behind a selector with the counts. The feed carries every change: nothing here reads on a timer.
import React, { useState } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { Text } from "react-native-paper";
import type { ChildRow } from "@micold/protocol";
import { BoardColumn } from "../../components/BoardColumn";
import { ChoiceGroup } from "../../components/ChoiceGroup";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { boardOf, boardProjects, PHASE_KEY, reachedCap, type BoardColumnView, type ColumnId } from "./board";
import { BoardItem } from "./BoardItem";
import { projectLabel } from "./coordinatorCauseKey";

export interface BoardPaneProps {
  coordinator: string;
  /** The registry identities the coordinator has selected. */
  projects: readonly string[];
  onOpenChild(child: ChildRow): void;
}

export function BoardPane({ coordinator, projects, onOpenChild }: BoardPaneProps) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  return (
    <View testID="coordinator-board" role="region" accessibilityLabel={t("board.title")} style={{ gap: spacing.md }}>
      <View style={{ gap: spacing.xs }}>
        <Text variant="titleMedium" role="heading" aria-level={2}>
          {t("board.title")}
        </Text>
        <Text variant="bodySmall">{t("board.hint")}</Text>
      </View>
      {boardProjects(snapshot, coordinator, projects).map((project) => (
        <ProjectBoardView key={project} project={project} coordinator={coordinator} onOpenChild={onOpenChild} />
      ))}
    </View>
  );
}

function ProjectBoardView({ project, coordinator, onOpenChild }: { project: string; coordinator: string; onOpenChild(child: ChildRow): void }) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const phone = useWindowDimensions().width < 600;
  const [shown, setShown] = useState<ColumnId>("todo");
  const name = projectLabel(project, snapshot?.projects);
  const columns = boardOf(snapshot, project, coordinator);
  const cap = reachedCap(snapshot, snapshot?.projectBoards?.find((b) => b.project === project));
  const id = `board-${project}`;
  const column = (c: BoardColumnView) => {
    const title = t(PHASE_KEY[c.id]);
    return (
      <BoardColumn
        key={c.id}
        testID={`${id}-${c.id}`}
        title={title}
        label={t("board.columnOf", { phase: title, project: name })}
        count={c.count}
        limit={c.limit}
        paused={c.paused}
        mark={c.mark}
        // On a phone the selector opened it already.
        foldable={c.id === "done" && !phone}
        wide={phone}
      >
        {c.items.map((task) => (
          <BoardItem key={task.id} task={task} coordinator={coordinator} onOpenChild={onOpenChild} />
        ))}
      </BoardColumn>
    );
  };
  const counts = (c: BoardColumnView) => (c.limit === undefined ? t("board.count", { count: c.count }) : t("board.countOfLimit", { count: c.count, limit: c.limit }));
  return (
    <View testID={id} style={{ gap: spacing.sm }}>
      <Text variant="titleSmall" role="heading" aria-level={3}>
        {name}
      </Text>
      {cap ? (
        <Text variant="bodySmall" testID={`${id}-cap`}>
          {t("board.capReached", cap)}
        </Text>
      ) : null}
      {columns.every((c) => c.items.length === 0) ? (
        <Text variant="bodySmall" testID={`${id}-empty`}>
          {t("board.empty")}
        </Text>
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
        <ScrollView horizontal tabIndex={0} accessibilityLabel={t("board.columns", { project: name })} role="group" testID={`${id}-columns`} contentContainerStyle={{ gap: spacing.sm, alignItems: "flex-start" }}>
          {columns.map(column)}
        </ScrollView>
      )}
    </View>
  );
}
