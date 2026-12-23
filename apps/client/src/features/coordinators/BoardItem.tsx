// One item of a board (#2814 FR-051, FR-053): its title, issue, pull requests, time in the phase and
// marks, each an icon with words; its plan on demand and a way to its worker's transcript. An item in
// TODO can be moved and cancelled by who may change things, and one that its dependency blocks can be
// freed of it. One in REVIEW/SHIP is decided about in a dialog (US4); only an owner approves. No item is
// moved between columns by hand.
import React, { useState } from "react";
import { Linking, ScrollView, View } from "react-native";
import { Button, Dialog, Text, useTheme } from "react-native-paper";
import type { ChildRow, TaskPlan, TaskRow } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useCallerRole, useMayChange } from "../../api/useMayChange";
import { AppDialog } from "../../components/AppDialog";
import { AppIcon } from "../../components/AppIcon";
import { RelativeTime } from "../../components/RelativeTime";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { shape, spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { BLOCK_KEY, isEnded, mayDecide, mayRetry, movesOf, openPrs, PHASE_KEY } from "./board";
import { projectLabel } from "./coordinatorCauseKey";
import type { DecisionAsk } from "./DecisionDialog";
import { PrChip } from "./PrChip";
import { useItemText } from "./useItemText";

export interface BoardItemProps {
  task: TaskRow;
  /** The coordinator whose page shows it. */
  coordinator: string;
  /** Opens the transcript of the item's worker. */
  onOpenChild(child: ChildRow): void;
  /** Asks for a decision about it. */
  onDecide(task: TaskRow, ask: DecisionAsk): void;
}

/** A mark of an item or a board: an icon with words. */
export function Mark({ icon, text, colour, testID }: { icon: string; text: string; colour?: string; testID?: string }) {
  const theme = useTheme();
  return (
    <View testID={testID} style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
      <AppIcon name={icon} size={16} color={colour ?? theme.colors.onSurfaceVariant} />
      <Text variant="bodySmall" style={{ flexShrink: 1, ...(colour ? { color: colour } : {}) }}>
        {text}
      </Text>
    </View>
  );
}

export function BoardItem({ task, coordinator, onOpenChild, onDecide }: BoardItemProps) {
  const t = useT();
  const theme = useTheme();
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
  const { wait, decision, error } = useItemText()(task);
  const bounces = task.bounces ?? 0;
  const maxBounces = snapshot?.projectBoards?.find((b) => b.project === task.project)?.rules.max_ci_bounces;
  const bounceCount = maxBounces === undefined ? t("board.count", { count: bounces }) : t("board.countOfLimit", { count: bounces, limit: maxBounces });
  const blockedByDependency = (task.blocks ?? []).some((b) => b.cause === "dependency");
  const issue = task.issue ?? undefined;
  const issueText = issue ? t("board.issue", { repository: issue.repository, number: issue.number }) : "";
  const moves = movesOf(snapshot, task);
  const move = (position: number | undefined) => position !== undefined && run(() => orchestrator.reorderQueueTask(id, position), () => {});
  const open = openPrs(snapshot, task);
  const noApproval: MessageId | null = !isOwner
    ? "board.approve.ownerOnly"
    : open.length === 0
      ? "board.approve.noPr"
      : open.some((p) => !p.head_full)
        ? "board.approve.unread"
        : null;
  const deciding = mayDecide(task);
  const retrying = mayRetry(task);
  const action = (name: "up" | "down" | "cancel" | "dependency" | "approve" | "changes" | "reject" | "retry", label: MessageId, full: MessageId, disabled: boolean, onPress: () => void) => (
    <Button mode="outlined" compact disabled={busy || disabled} testID={`task-${name}-${id}`} accessibilityLabel={t(full, { title: task.title })} onPress={onPress}>
      {t(label)}
    </Button>
  );
  return (
    <View testID={`task-${id}`} role="group" accessibilityLabel={task.title} style={{ gap: spacing.xs, padding: spacing.sm, borderRadius: shape.small, backgroundColor: theme.colors.surfaceVariant }}>
      <Text variant="bodyLarge" testID={`task-title-${id}`}>
        {task.title}
      </Text>
      {isEnded(task) ? (
        <Text variant="labelMedium" testID={`task-ending-${id}`}>
          {t(PHASE_KEY[task.phase])}
        </Text>
      ) : null}
      {own ? null : (
        <Text variant="bodySmall" testID={`task-coordinator-${id}`}>
          {t("board.otherCoordinator", { name: owner ?? t("board.unknownCoordinator") })}
        </Text>
      )}
      {issue ? (
        issue.url ? (
          <Text variant="bodySmall" accessibilityRole="link" testID={`task-issue-${id}`} style={{ color: theme.colors.primary, textDecorationLine: "underline" }} onPress={() => void Linking.openURL(issue.url!)}>
            {issueText}
          </Text>
        ) : (
          <Text variant="bodySmall" testID={`task-issue-${id}`}>
            {issueText}
          </Text>
        )
      ) : null}
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs }}>
        <Text variant="bodySmall">{t(isEnded(task) ? "board.ended" : "board.since")}</Text>
        <RelativeTime at={task.phase_since * 1000} testID={`task-since-${id}`} />
      </View>
      {(task.blocks ?? []).map((b) => (
        <Mark
          key={b.cause}
          testID={`task-block-${id}-${b.cause}`}
          icon="alert-octagon-outline"
          colour={theme.colors.error}
          text={t("board.blocked", { cause: t(BLOCK_KEY[b.cause]) })}
        />
      ))}
      {bounces > 0 ? <Mark testID={`task-bounces-${id}`} icon="undo-variant" text={t("board.bounces", { count: bounceCount })} /> : null}
      {task.returning ? <Mark testID={`task-returning-${id}`} icon="arrow-u-left-top" text={t("board.returning")} /> : null}
      {task.merged_without_approval ? <Mark testID={`task-unapproved-${id}`} icon="shield-alert-outline" colour={theme.colors.error} text={t("board.mergedWithoutApproval")} /> : null}
      {decision ? <Mark testID={`task-decision-${id}`} icon="account-check-outline" text={decision} /> : null}
      {task.decision?.merging ? <Mark testID={`task-merging-${id}`} icon="source-merge" text={t("board.merging")} /> : null}
      {task.phase === "review_ship" && task.review_overdue ? <Mark testID={`task-overdue-${id}`} icon="bell-outline" text={t("board.overdue")} /> : null}
      {wait ? <Mark testID={`task-wait-${id}`} icon="timer-sand" text={wait} /> : null}
      {error ? <Mark testID={`task-decision-error-${id}`} icon="alert-circle-outline" text={error} /> : null}
      {task.parked ? <Mark testID={`task-parked-${id}`} icon="sleep" text={t("board.parked")} /> : null}
      {task.fast_path ? <Mark testID={`task-fast-path-${id}`} icon="fast-forward" text={t("board.fastPath")} /> : null}
      {task.plan?.post_error ? <Mark testID={`task-plan-unposted-${id}`} icon="comment-alert-outline" text={t("board.planNotPosted")} /> : null}
      {prs.map((p) => (
        <PrChip key={p.key} label={projectLabel(p.project, snapshot?.projects)} repository={p.repository} number={p.number} pr={p} testID={`task-pr-${id}-${p.number}`} />
      ))}
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
        {task.plan ? (
          <Button compact disabled={busy} testID={`task-plan-${id}`} accessibilityLabel={t("board.planOf", { title: task.title })} onPress={() => run(() => orchestrator.getTaskPlan(id), setPlan)}>
            {t("board.plan")}
          </Button>
        ) : null}
        {child?.session ? (
          <Button compact testID={`task-open-${id}`} accessibilityLabel={t("board.workerOf", { title: task.title })} onPress={() => onOpenChild(child)}>
            {t("board.worker")}
          </Button>
        ) : null}
      </View>
      {mayChange && own && (task.phase === "todo" || blockedByDependency || deciding || retrying) ? (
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
          {deciding ? (
            <>
              {action("approve", "board.approve.short", "board.approve.full", noApproval !== null, () => onDecide(task, "approve"))}
              {action("changes", "board.changes.short", "board.changes.full", false, () => onDecide(task, "changes"))}
              {action("reject", "board.reject.short", "board.reject.full", false, () => onDecide(task, "reject"))}
              {noApproval ? (
                <Text variant="bodySmall" testID={`task-approve-why-${id}`}>
                  {t(noApproval)}
                </Text>
              ) : null}
            </>
          ) : null}
          {retrying ? action("retry", "board.retry.short", "board.retry.full", false, () => run(() => orchestrator.retryMerge(id), () => {})) : null}
        </View>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`task-failure-${id}`}>
          {t(failure)}
        </Text>
      ) : null}
      <AppDialog
        visible={plan !== null}
        onDismiss={() => setPlan(null)}
        title={t("board.planOf", { title: task.title })}
        testID="task-plan-dialog"
        actions={<Button onPress={() => setPlan(null)}>{t("board.close")}</Button>}
      >
        <Dialog.ScrollArea style={{ maxHeight: 420 }}>
          <ScrollView tabIndex={0}>
            <Text variant="bodyMedium" selectable testID="task-plan-body">
              {plan?.body}
            </Text>
          </ScrollView>
        </Dialog.ScrollArea>
      </AppDialog>
    </View>
  );
}
