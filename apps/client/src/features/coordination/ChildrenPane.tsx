// A coordinator's workers (#2778 M4, US3, FR-020..FR-024; 3069 FR-209): a table with a row each, named
// by its task, or by its project without one, with its state, project chip and repository count, model
// and effort, last activity and pull requests; needing the user first, then by last activity; finished
// rows greyed and collapsed. A row's name opens the worker's transcript.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import type { ChildRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { AppButton, AppTable, AppText, StateMark, useTableStacked, type AppTableColumn, type AppTableRow } from "../../ui";
import { LIST_ROW_MIN_HEIGHT } from "../../ui/AppListRow";
import { TOUCH_TARGET } from "../../ui/IconAction";
import { RelativeTime } from "../../ui/RelativeTime";
import { EmptyState } from "../../ui/EmptyState";
import { useMayChange } from "../../platform/api/useMayChange";
import { PR_COLUMN_MIN_WIDTH, TIME_COLUMN_MIN_WIDTH, WORKERS_TABLE_MIN_WIDTH } from "../../theme/layout";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { childShown, isFinished, shownChoice, sortChildren } from "./child";
import { effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";
import { projectLabel } from "./coordinatorCauseKey";
import { useOlder } from "./useOlder";
import { KeptPod, WorkerPodState } from "./WorkerPod";
import { isOffered } from "./worker";
import { PrChip, PrsList, findPr } from "./PrChip";
import { ReviewTaskButton, reviewTarget } from "../review/ReviewTaskButton";
import { WorkerTokenMenu } from "./WorkerTokenMenu";

export interface ChildrenPaneProps {
  coordinator: string;
  onOpenChild(child: ChildRow): void;
  onOpenQuestion(requestId: string): void;
}

/** The worker's menu, in the place that the row's layout gives it. */
function RowMenu({ stacked, worker, title }: { stacked: boolean; worker: ChildRow; title: string }) {
  return useTableStacked() === stacked ? <WorkerTokenMenu worker={worker} title={title} prefix="child" /> : null;
}

export function ChildrenPane({ coordinator, onOpenChild, onOpenQuestion }: ChildrenPaneProps) {
  const t = useT();
  const mayChange = useMayChange();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [showFinished, setShowFinished] = useState(false);
  const sorted = sortChildren(snapshot?.children ?? [], coordinator);
  const live = sorted.filter((c) => !isFinished(c));
  const finished = sorted.filter(isFinished);
  const olderWorkers = snapshot?.coordinators?.find((c) => c.id === coordinator)?.older_workers ?? 0;
  const done = useOlder(finished, olderWorkers, [coordinator], "children-older");
  const columns: AppTableColumn[] = [
    { id: "task", label: t("child.table.task"), flex: 3 },
    { id: "state", label: t("child.table.state"), flex: 2 },
    { id: "project", label: t("child.table.project"), flex: 2 },
    { id: "choices", label: t("child.table.choices"), flex: 2 },
    { id: "activity", label: t("child.table.activity"), flex: 1, min: TIME_COLUMN_MIN_WIDTH, named: true },
    { id: "prs", label: t("child.table.prs"), flex: 2, min: PR_COLUMN_MIN_WIDTH },
  ];
  const row = (c: ChildRow): AppTableRow => {
    const project = projectLabel(c.project, snapshot?.projects);
    const task = snapshot?.tasks?.find((x) => x.unit === c.unit);
    const name = task?.title ?? project;
    const session = snapshot?.sessions.find((x) => x.id === c.session);
    const runsOn = session ? shownChoice(session) : null;
    const { word, ...mark } = childShown(c, task);
    const state = t(word);
    const lastActive = c.pod?.without_pod?.last_active;
    return {
      key: c.unit,
      testID: `child-line-${c.unit}`,
      dimmed: isFinished(c),
      cells: [
        <React.Fragment key="task">
          <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
            <View style={{ flex: 1, minWidth: 0 }}>
              <Opener testID={`child-row-${c.unit}`} label={t("child.open", { name, state })} onPress={() => onOpenChild(c)}>
                <AppText role="bodyStrong" tone="accent" testID={`child-name-${c.unit}`}>
                  {name}
                </AppText>
              </Opener>
            </View>
            <RowMenu stacked={false} worker={c} title={name} />
          </View>
          <WorkerPodState pod={c.pod} testID={`child-pod-${c.unit}`} />
          {isOffered(c.pod) ? <KeptPod unit={c.unit} pod={c.pod} project={project} held={task?.hold != null} /> : null}
        </React.Fragment>,
        // Stacked, the row's menu ends this line: the name keeps the whole width to open the worker (FR-209).
        <View key="state" style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.xs }}>
          {/* Its chip and button keep their own width. */}
          <View style={{ flex: 1, minWidth: 0, alignItems: "flex-start", gap: spacing.xs }}>
            <StateMark {...mark} label={state} textTestID={`child-state-${c.unit}`} />
            {c.ready_to_close ? (
              // Words, not a pill: they wrap in a narrow column.
              <AppText role="caption" tone="accent" testID={`child-ready-${c.unit}`}>
                {t("child.readyToClose")}
              </AppText>
            ) : null}
            {c.state === "waiting_on_user" && c.question ? <AppButton compact testID={`child-question-${c.unit}`} label={t("child.toQuestion")} onPress={() => onOpenQuestion(c.question!)} /> : null}
          </View>
          <RowMenu stacked worker={c} title={name} />
        </View>,
        <AppText key="project" role="caption" testID={`child-project-${c.unit}`}>
          {`${project} · ${t("child.repositories", { count: c.workspace.length })}`}
        </AppText>,
        runsOn ? (
          <AppText key="choices" role="caption" testID={`child-choices-${c.unit}`}>
            {t("child.choices", { model: modelLabel(t, runsOn.model), effort: effortLabel(t, runsOn.effort) })}
          </AppText>
        ) : null,
        // Of one without a pod it can be days ago.
        lastActive ? (
          <RelativeTime key="activity" at={lastActive * 1000} testID={`child-time-${c.unit}`} />
        ) : (
          <AppText key="activity" role="caption" testID={`child-time-${c.unit}`}>
            {c.last_activity > 0 ? new Date(c.last_activity * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : t("child.noActivity")}
          </AppText>
        ),
        c.prs.length > 0 || reviewTarget(snapshot, undefined, c.unit) ? <View key="prs" style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs }}>
          {c.prs.map((pr) => (
            <PrChip
              key={`${pr.repository}#${pr.number}`}
              testID={`child-pr-${c.unit}`}
              short="state"
              label={project}
              repository={pr.repository}
              number={pr.number}
              pr={findPr(snapshot?.prs, c.project, pr.repository, pr.number)}
            />
          ))}
          <ReviewTaskButton unit={c.unit} />
        </View> : null,
      ],
    };
  };
  return (
    <View testID="coordinator-children" role="region" accessibilityLabel={t("coordinator.page.children")} style={{ gap: spacing.xs }}>
      <AppText role="heading" heading level={2}>
        {t("coordinator.page.children")}
      </AppText>
      {sorted.length === 0 && done.total === 0 ? (
        <EmptyState testID="children-empty" icon="account-group-outline" title={t("child.childrenEmpty")} text={t(mayChange ? "child.childrenEmptyHint" : "child.childrenEmptyHint.viewer")} />
      ) : (
        <AppTable testID="children-list" stackBelow={WORKERS_TABLE_MIN_WIDTH} label={t("coordinator.page.children")} columns={columns} rows={[...live, ...(showFinished ? done.shown : [])].map(row)} />
      )}
      {showFinished ? done.control : null}
      {done.total > 0 ? (
        <View style={{ alignSelf: "flex-start" }}>
          <AppButton
            compact
            testID="children-finished-toggle"
            label={`${t("child.finished", { count: done.total })} · ${t(showFinished ? "child.hideFinished" : "child.showFinished")}`}
            onPress={() => setShowFinished((v) => !v)}
          />
        </View>
      ) : null}
      <PrsList coordinator={coordinator} />
    </View>
  );
}

/** A row's way to its worker: the whole width of its cell, and as high as a finger needs in a stacked row. */
function Opener({ testID, label, onPress, children }: { testID: string; label: string; onPress(): void; children: React.ReactNode }) {
  const stacked = useTableStacked();
  return (
    <Pressable testID={testID} accessibilityRole="link" accessibilityLabel={label} onPress={onPress} style={{ alignSelf: "stretch", justifyContent: "center", minHeight: stacked ? TOUCH_TARGET : LIST_ROW_MIN_HEIGHT }}>
      {children}
    </Pressable>
  );
}
