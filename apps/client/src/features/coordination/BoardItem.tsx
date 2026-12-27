// One item of a board (#2814 FR-051, FR-053): its title, issue, pull requests, time in the phase and
// marks, each an icon with words; its plan on demand and a way to its worker's transcript. An item in
// TODO can be moved and cancelled by who may change things, and one that its dependency blocks can be
// freed of it. One in REVIEW/SHIP is decided about in a dialog (US4); only an owner approves. No item is
// moved between columns by hand.
import React, { useState } from "react";
import { Linking, View } from "react-native";
import type { ChildRow, TaskPlan, TaskRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useCallerRole, useMayChange } from "../../platform/api/useMayChange";
import { AppButton } from "../../ui/AppButton";
import { AppCard } from "../../ui/AppCard";
import { TextLink } from "../../ui/TextLink";
import { AppDialog, AppDialogScroll } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import { RelativeTime } from "../../ui/RelativeTime";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { approvalObstacle, BLOCK_KEY, CHECK_WAITS, isEnded, mayDecide, mayRetry, movesOf, openPrs, PHASE_KEY } from "./board";
import { projectLabel } from "./coordinatorCauseKey";
import type { DecisionAsk } from "./DecisionDialog";
import { Mark } from "./Mark";
import { PrChip } from "./PrChip";
import { StartRefusal } from "./StartRefusal";
import { useItemText } from "./useItemText";
import { WorkerPodState } from "./WorkerPod";

export interface BoardItemProps {
  task: TaskRow;
  /** The coordinator whose page shows it. */
  coordinator: string;
  /** Opens the transcript of the item's worker. */
  onOpenChild(child: ChildRow): void;
  /** Asks for a decision about it. */
  onDecide(task: TaskRow, ask: DecisionAsk): void;
  /** Asks which tasks to put on hold so that it runs before all others (#2956). */
  onRunFirst(task: TaskRow): void;
}

export function BoardItem({ task, coordinator, onOpenChild, onDecide, onRunFirst }: BoardItemProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const isOwner = useCallerRole() === "owner";
  const { busy, failure, run } = useRequest();
  const [plan, setPlan] = useState<TaskPlan | null>(null);
  const snapshot = useSnapshot((s) => s.snapshot);
  const id = task.id;
  const own = task.coordinator === coordinator;
  const owner = own ? undefined : snapshot?.coordinators?.find((c) => c.id === task.coordinator)?.name;
  const unit = task.unit ?? undefined;
  const child = unit === undefined ? undefined : snapshot?.children?.find((c) => c.unit === unit);
  const prs = unit === undefined ? [] : (snapshot?.prs ?? []).filter((p) => p.units?.includes(unit));
  const { wait, decision, error, hold, first, lacks, holders } = useItemText()(task);
  const bounces = task.bounces ?? 0;
  const maxBounces = snapshot?.projectBoards?.find((b) => b.project === task.project)?.rules.max_ci_bounces;
  const bounceCount = maxBounces === undefined ? t("board.count", { count: bounces }) : t("board.countOfLimit", { count: bounces, limit: maxBounces });
  const blockedByDependency = (task.blocks ?? []).some((b) => b.cause === "dependency");
  const issue = task.issue ?? undefined;
  const issueText = issue ? t("board.issue", { repository: issue.repository, number: issue.number }) : "";
  const moves = movesOf(snapshot, task);
  const move = (position: number | undefined) => position !== undefined && run(() => orchestrator.reorderQueueTask(id, position), () => {});
  const noApproval = approvalObstacle(isOwner, openPrs(snapshot, task));
  const deciding = mayDecide(task);
  const rejecting = mayDecide(task, true);
  const retrying = mayRetry(task);
  const action = (name: "up" | "down" | "cancel" | "dependency" | "approve" | "changes" | "reject" | "retry" | "hold" | "resume" | "first" | "unfirst", label: MessageId, full: MessageId, disabled: boolean, onPress: () => void) => (
    <AppButton emphasis="tonal" disabled={busy || disabled} testID={`task-${name}-${id}`} accessibilityLabel={t(full, { title: task.title })} onPress={onPress} label={t(label)} />
  );
  return (
    <AppCard testID={`task-${id}`} label={task.title} padding="sm" gap="xs">
      <AppText role="bodyStrong" testID={`task-title-${id}`}>
        {task.title}
      </AppText>
      {isEnded(task) ? (
        <AppText role="labelMedium" testID={`task-ending-${id}`}>
          {t(PHASE_KEY[task.phase])}
        </AppText>
      ) : null}
      {own ? null : (
        <AppText role="caption" tone="muted" testID={`task-coordinator-${id}`}>
          {t("board.otherCoordinator", { name: owner ?? t("board.unknownCoordinator") })}
        </AppText>
      )}
      {issue ? (
        issue.url ? (
          <TextLink label={issueText} href={issue.url} testID={`task-issue-${id}`} onPress={() => void Linking.openURL(issue.url!)} />
        ) : (
          <AppText role="caption" tone="muted" testID={`task-issue-${id}`}>
            {issueText}
          </AppText>
        )
      ) : null}
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs }}>
        <AppText role="caption" tone="muted">{t(isEnded(task) ? "board.ended" : "board.since")}</AppText>
        <RelativeTime at={task.phase_since * 1000} testID={`task-since-${id}`} />
      </View>
      {hold ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs }}>
          <Mark testID={`task-hold-mark-${id}`} icon="pause-circle-outline" text={hold} />
          <RelativeTime at={task.hold!.since * 1000} testID={`task-hold-since-${id}`} />
        </View>
      ) : null}
      {task.hold?.stopping ? <Mark testID={`task-hold-stopping-${id}`} icon="timer-sand" text={t("board.hold.stopping")} /> : null}
      {task.hold && task.pod ? <Mark testID={`task-hold-pod-${id}`} icon="server-outline" text={t("board.hold.pod")} /> : null}
      {first ? <Mark testID={`task-first-mark-${id}`} icon="flag-outline" text={first} /> : null}
      {lacks ? <Mark testID={`task-first-lacks-${id}`} icon="timer-sand" text={lacks} /> : null}
      {holders.map((h) => (
        <AppText key={h.task} role="caption" tone="muted" testID={`task-first-holder-${id}-${h.task}`}>
          {h.text}
        </AppText>
      ))}
      {(task.blocks ?? []).map((b) => (
        <Mark
          key={b.cause}
          testID={`task-block-${id}-${b.cause}`}
          icon="alert-octagon-outline"
          tone="danger"
          text={t("board.blocked", { cause: b.detail ? `${t(BLOCK_KEY[b.cause])} (${b.detail})` : t(BLOCK_KEY[b.cause]) })}
        />
      ))}
      {task.start_refusal ? <StartRefusal task={id} refusal={task.start_refusal} /> : null}
      <WorkerPodState pod={task.pod} ended={task.start_cause} testID={`task-pod-${id}`} />
      {bounces > 0 ? <Mark testID={`task-bounces-${id}`} icon="undo-variant" text={t("board.bounces", { count: bounceCount })} /> : null}
      {task.returning ? <Mark testID={`task-returning-${id}`} icon="arrow-u-left-top" text={t("board.returning")} /> : null}
      {task.merged_without_approval ? <Mark testID={`task-unapproved-${id}`} icon="shield-alert-outline" tone="danger" text={t("board.mergedWithoutApproval")} /> : null}
      {decision ? <Mark testID={`task-decision-${id}`} icon="account-check-outline" text={decision} /> : null}
      {task.decision?.merging ? <Mark testID={`task-merging-${id}`} icon="source-merge" text={t("board.merging")} /> : null}
      {task.phase === "review_ship" && task.review_overdue ? <Mark testID={`task-overdue-${id}`} icon="bell-outline" text={t("board.overdue")} /> : null}
      {task.waits_since != null && !lacks ? <Mark testID={`task-resumed-${id}`} icon="timer-sand" text={t("board.hold.waits")} /> : null}
      {wait && (!task.hold || CHECK_WAITS.has(task.waiting!.cause)) ? <Mark testID={`task-wait-${id}`} icon="timer-sand" text={wait} /> : null}
      {error ? <Mark testID={`task-decision-error-${id}`} icon="alert-circle-outline" text={error} /> : null}
      {task.parked ? <Mark testID={`task-parked-${id}`} icon="sleep" text={t("board.parked")} /> : null}
      {task.fast_path ? <Mark testID={`task-fast-path-${id}`} icon="fast-forward" text={t("board.fastPath")} /> : null}
      {task.plan?.post_error ? <Mark testID={`task-plan-unposted-${id}`} icon="comment-alert-outline" text={t("board.planNotPosted")} /> : null}
      {prs.map((p) => (
        <PrChip key={p.key} label={projectLabel(p.project, snapshot?.projects)} repository={p.repository} number={p.number} pr={p} testID={`task-pr-${id}-${p.number}`} />
      ))}
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
        {task.plan ? (
          <AppButton disabled={busy} testID={`task-plan-${id}`} accessibilityLabel={t("board.planOf", { title: task.title })} onPress={() => run(() => orchestrator.getTaskPlan(id), setPlan)} label={t("board.plan")} />
        ) : null}
        {child?.session ? (
          <AppButton testID={`task-open-${id}`} accessibilityLabel={t("board.workerOf", { title: task.title })} onPress={() => onOpenChild(child)} label={t("board.worker")} />
        ) : null}
      </View>
      {mayChange && own && (task.phase === "todo" || blockedByDependency || rejecting || retrying) ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
          {task.phase === "todo" ? (
            <>
              {action("up", "board.up", "board.moveUp", moves.up === undefined, () => move(moves.up))}
              {action("down", "board.down", "board.moveDown", moves.down === undefined, () => move(moves.down))}
              {action("cancel", "board.cancelShort", "board.cancel", false, () => run(() => orchestrator.cancelQueueTask(id), () => {}))}
            </>
          ) : null}
          {blockedByDependency
            ? action("dependency", "board.removeDependencyShort", "board.removeDependency", false, () => run(() => orchestrator.removeTaskDependency(id), () => {}))
            : null}
          {rejecting ? (
            <>
              {deciding ? action("approve", "board.approve.short", "board.approve.full", noApproval !== null, () => onDecide(task, "approve")) : null}
              {deciding ? action("changes", "board.changes.short", "board.changes.full", false, () => onDecide(task, "changes")) : null}
              {action("reject", "board.reject.short", "board.reject.full", false, () => onDecide(task, "reject"))}
              {deciding && noApproval ? (
                <AppText role="caption" tone="muted" testID={`task-approve-why-${id}`}>
                  {t(noApproval)}
                </AppText>
              ) : null}
            </>
          ) : null}
          {retrying ? action("retry", "board.retry.short", "board.retry.full", false, () => run(() => orchestrator.retryMerge(id), () => {})) : null}
        </View>
      ) : null}
      {mayChange && !isEnded(task) ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
          {task.hold
            ? action("resume", "board.hold.resume.short", "board.hold.resume.full", false, () => run(() => orchestrator.resumeTask(id), () => {}))
            : action("hold", "board.hold.hold.short", "board.hold.hold.full", false, () => run(() => orchestrator.holdTask(id), () => {}))}
          {task.first?.place === 1 && !task.first.lacks ? null : action("first", "board.first.run.short", "board.first.run.full", false, () => onRunFirst(task))}
          {task.first ? action("unfirst", "board.first.clear.short", "board.first.clear.full", false, () => run(() => orchestrator.clearTaskFirst(id), () => {})) : null}
        </View>
      ) : null}
      {failure ? (
        <AppText accessibilityRole="alert" role="caption" tone="danger" testID={`task-failure-${id}`}>
          {t(failure)}
        </AppText>
      ) : null}
      <AppDialog
        visible={plan !== null}
        onDismiss={() => setPlan(null)}
        title={t("board.planOf", { title: task.title })}
        testID="task-plan-dialog"
        actions={<AppButton label={t("board.close")} onPress={() => setPlan(null)} />}
      >
        <AppDialogScroll tabStop maxHeight={420}>
          <AppText selectable testID="task-plan-body">
            {plan?.body}
          </AppText>
        </AppDialogScroll>
      </AppDialog>
    </AppCard>
  );
}
