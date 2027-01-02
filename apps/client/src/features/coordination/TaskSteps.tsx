// Which steps of a task's flow ran (#3061 US2): one line on its card, and each step with its result, its commit and the
// reason in a small dialog. The card has the short form; the whole list is read when the dialog opens and again when
// the row says that it changed, so every open window follows. It is what the worker says, and no proof.
import React, { useCallback, useEffect } from "react";
import { View } from "react-native";
import type { ActionView, PrRow, StepsView, StepView, TaskStepsRow } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { Translator } from "../../i18n/translator";
import { useApi } from "../../platform/api/ApiProvider";
import { useLazyRead } from "../../platform/api/useRead";
import { spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui";
import { AppBanner } from "../../ui/AppBanner";
import { AppButton } from "../../ui/AppButton";
import { AppDialog, AppDialogScroll } from "../../ui/AppDialog";
import { AppLoading } from "../../ui/AppLoading";
import { AppPill } from "../../ui/AppPill";
import { EmptyState } from "../../ui/EmptyState";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { Mark } from "./Mark";
import { LEFT_OUT_KEY, MOST_ATTEMPTS, STEP_STATE, whyText, WithCommit } from "./stepTexts";

/** Where the flow of the task `task` stands, on its card; under a preset with named flows it names the flow. */
export function StepsLine({ task, steps }: { task: string; steps: TaskStepsRow }) {
  const t = useT();
  const testID = `task-steps-line-${task}`;
  if (!steps.known) return <Mark testID={testID} icon="help-circle-outline" text={t("board.steps.unknown")} />;
  const at = steps.standing;
  const { flow } = steps;
  if (!at) {
    const count = { passed: steps.passed ?? 0, total: steps.total ?? 0 };
    return <Mark testID={testID} icon="format-list-checks" text={flow ? t("board.steps.flow.count", { flow, ...count }) : t("board.steps.count", count)} />;
  }
  const where = { action: at.action, name: at.name };
  if (!at.stopped) return <Mark testID={testID} icon="progress-clock" text={flow ? t("board.steps.flow.underWay", { flow, ...where }) : t("board.steps.underWay", where)} />;
  const reason = whyText(t, at);
  return (
    <View testID={testID} style={{ gap: spacing.xs }}>
      <Mark icon="pause-circle-outline" tone="danger" text={flow ? t("board.steps.flow.stopped", { flow, ...where }) : t("board.steps.stopped", where)} />
      {reason ? <AppText role="caption">{reason}</AppText> : null}
    </View>
  );
}

/** Under a preset with named flows: the flow and its review rounds, or that none is chosen yet. */
function flowSummary(t: Translator["t"], { flow, flows, rounds }: StepsView): string | null {
  if (!flows) return null;
  if (!flow) return t("board.steps.flow.none");
  const count = Object.values(rounds ?? {}).reduce((sum, { clean, changes }) => sum + clean + changes, 0);
  return [t("board.steps.flow.name", { flow }), ...(count > 0 ? [t("board.steps.flow.rounds", { value: count })] : [])].join(" · ");
}

const COLUMN_KEY: Record<string, MessageId> = {
  todo: "board.phase.todo",
  plan: "board.phase.plan",
  implement: "board.phase.implement",
  done: "board.phase.done",
};

/** The actions in the order of the flow, those of one column together. */
function byColumn(actions: readonly ActionView[]): { column: string; actions: ActionView[] }[] {
  const groups: { column: string; actions: ActionView[] }[] = [];
  for (const action of actions) {
    const last = groups.at(-1);
    if (last?.column === action.column) last.actions.push(action);
    else groups.push({ column: action.column, actions: [action] });
  }
  return groups;
}

/** The commit of the task's newest pull request in each repository. */
function newestHeads(prs: readonly PrRow[]): Map<string, string> {
  const newest = new Map<string, PrRow>();
  for (const pr of prs) if (pr.number > (newest.get(pr.repository)?.number ?? 0)) newest.set(pr.repository, pr);
  return new Map([...newest].flatMap(([repository, { head_full }]) => (head_full ? [[repository, head_full]] : [])));
}

const ROW = { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs } as const;

interface StepProps {
  step: StepView;
  /** What its action was left out for is said once, over its steps. */
  leftOutAbove: boolean;
  /** See `newestHeads`. */
  heads: Map<string, string>;
  /** Whether each commit names its repository. */
  named: boolean;
  nameOf(step: string): string;
  /** The dialog's translator: this renders in a portal, outside the intl provider. */
  i18n: Translator;
}

function Step({ step, leftOutAbove, heads, named, nameOf, i18n }: StepProps) {
  const { t, formatDateTime } = i18n;
  const { text, tone, icon } = STEP_STATE[step.state.kind];
  const ended = step.state.kind !== "under_way";
  const older = ended && step.commits.some(({ repository, commit }) => (heads.get(repository) ?? commit) !== commit);
  const uncommitted = ended && step.commits.length > 0 && !step.clean;
  const reason = step.state.kind === "left_out" ? (leftOutAbove ? null : t(LEFT_OUT_KEY[step.state.why])) : whyText(t, step, nameOf);
  const facts = [
    ...step.commits.map(({ repository, commit }) => (
      <React.Fragment key={repository}>
        {named ? `${repository} ` : ""}
        <WithCommit t={i18n.t} id="board.steps.commit" commit={commit} />
      </React.Fragment>
    )),
    ...(step.at ? [formatDateTime(new Date(step.at))] : []),
    ...(step.attempts > 0 ? [t("board.steps.attempts", { used: step.attempts, limit: MOST_ATTEMPTS })] : []),
  ];
  return (
    <View testID={`task-step-${step.id}`} style={{ gap: spacing.xs }}>
      <View style={ROW}>
        <View style={{ flexShrink: 1 }}>
          <AppText>{step.name}</AppText>
        </View>
        <AppPill label={t(text)} tone={tone} icon={icon} />
        {older ? <AppPill label={t("board.steps.olderCommit")} tone="warning" icon="alert-outline" /> : null}
        {uncommitted ? <AppPill label={t("board.steps.uncommitted")} tone="warning" icon="alert-outline" /> : null}
      </View>
      {facts.length > 0 ? (
        <AppText role="caption" tone="muted">
          {facts.map((fact, at) => (
            <React.Fragment key={at}>
              {at > 0 ? " · " : ""}
              {fact}
            </React.Fragment>
          ))}
        </AppText>
      ) : null}
      {reason ? <AppText role="caption">{reason}</AppText> : null}
    </View>
  );
}

function Action({ action, t, children }: { action: ActionView; t: Translator["t"]; children: React.ReactNode }) {
  const { state } = action;
  const why =
    state.kind === "skipped" ? t("board.steps.skippedWhy", { reason: state.reason }) : state.kind === "left_out" ? t(LEFT_OUT_KEY[state.why]) : state.kind === "nothing_to_do" ? t("board.steps.nothingToDo") : null;
  return (
    <View testID={`task-action-${action.action}`} style={{ gap: spacing.sm }}>
      <View style={{ gap: spacing.xs }}>
        <View style={ROW}>
          <View style={{ flexShrink: 1 }}>
            <AppText role="bodyStrong" heading level={3}>
              {action.action}
            </AppText>
          </View>
          {state.kind === "skipped" ? <AppPill label={t("board.steps.state.skipped")} icon="minus-circle-outline" /> : null}
        </View>
        {why ? <AppText role="caption">{why}</AppText> : null}
      </View>
      {children}
    </View>
  );
}

/** The task `task` and every step of its flow, read on show and again when its row says that it changed. */
function useTaskSteps(id: string) {
  const { orchestrator } = useApi();
  const snapshot = useSnapshot((s) => s.snapshot);
  const task = snapshot?.tasks?.find((one) => one.id === id);
  const prs = (snapshot?.prs ?? []).filter((pr) => task?.unit && pr.units?.includes(task.unit));
  const read = useLazyRead(useCallback(() => orchestrator.getTaskSteps(id), [orchestrator, id]));
  const { reload } = read;
  const { known = false, version } = task?.steps ?? {};
  useEffect(() => {
    if (known) reload();
  }, [known, version, reload]);
  return { task, prs, read, known, view: known ? read.value?.steps : undefined };
}

interface StepsBodyProps {
  steps: ReturnType<typeof useTaskSteps>;
  i18n: Translator;
  /** What holds the list: a dialog scrolls it, a column already scrolls. */
  frame(list: React.ReactNode): React.ReactNode;
}

/** The list of steps, or why there is none; `i18n` is passed since a dialog renders outside the intl provider. */
function StepsBody({ steps: { prs, read, known, view }, i18n, frame }: StepsBodyProps) {
  const { t } = i18n;
  const all = view?.actions.flatMap((a) => a.steps) ?? [];
  const named = new Set(all.flatMap((s) => s.commits.map((c) => c.repository))).size > 1;
  const heads = newestHeads(prs);
  const nameOf = (step: string) => all.find((s) => s.id === step)?.name ?? step;
  const summary = view ? flowSummary(t, view) : null;
  return (
    <>
      {known && read.failure ? (
        <AppBanner tone="error" testID="task-steps-failed" text={t("board.steps.unread", { reason: t(read.failure) })} action={{ label: t("board.steps.retry"), onPress: read.reload, disabled: read.loading }} />
      ) : null}
      {!known ? <EmptyState testID="task-steps-unknown" icon="help-circle-outline" title={t("board.steps.unknown")} text={t("board.steps.unknownText")} /> : null}
      {known && !view && !read.failure ? <AppLoading testID="task-steps-loading" label={t("board.steps.loading")} /> : null}
      {view
        ? frame(
            <View style={{ gap: spacing.lg }}>
              {summary ? (
                <AppText role="caption" tone="muted" testID="task-steps-flow">
                  {summary}
                </AppText>
              ) : null}
              {byColumn(view.actions).map(({ column, actions }, at) => (
                <View key={at} style={{ gap: spacing.md }}>
                  <AppText role="bodyStrong" tone="muted" heading level={2}>
                    {COLUMN_KEY[column] ? t(COLUMN_KEY[column]) : column}
                  </AppText>
                  {actions.map((action) => (
                    <Action key={action.action} action={action} t={t}>
                      {action.steps.map((step) => (
                        <Step key={step.id} step={step} leftOutAbove={action.state.kind === "left_out"} heads={heads} named={named} nameOf={nameOf} i18n={i18n} />
                      ))}
                    </Action>
                  ))}
                </View>
              ))}
            </View>,
          )
        : null}
    </>
  );
}

/** The steps of the task `task`, open until it is dismissed, whichever column the task moves to. */
export function StepsDialog({ task: id, onDismiss }: { task: string; onDismiss(): void }) {
  const i18n = useTranslator();
  const { t } = i18n;
  const steps = useTaskSteps(id);
  return (
    <AppDialog visible onDismiss={onDismiss} title={t("board.steps.of", { title: steps.task?.title ?? "" })} testID="task-steps-dialog" actions={<AppButton label={t("board.close")} onPress={onDismiss} />}>
      <StepsBody
        steps={steps}
        i18n={i18n}
        frame={(list) => (
          <AppDialogScroll tabStop maxHeight={420} testID="task-steps-list">
            {list}
          </AppDialogScroll>
        )}
      />
    </AppDialog>
  );
}

/** The same steps in place, for a worker's column. */
export function TaskStepsList({ task: id }: { task: string }) {
  const i18n = useTranslator();
  const steps = useTaskSteps(id);
  return <StepsBody steps={steps} i18n={i18n} frame={(list) => <View testID="task-steps-list">{list}</View>} />;
}
