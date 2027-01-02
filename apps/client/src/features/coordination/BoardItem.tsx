// One item of a board (#2814 FR-051, FR-053): its title, issue, pull requests, time in the phase and
// marks, each an icon with words; its plan on demand and a way to its worker's transcript. An item in
// TODO can be moved and cancelled by who may change things, and one that its dependency blocks can be
// freed of it. One in REVIEW/SHIP is decided about in a dialog (US4); only an owner approves. No item is
// moved between columns by hand.
import React, { useRef } from "react";
import { useOpenTokenUse } from "../sessions/tokenUse/open";
import { Linking, useWindowDimensions, View } from "react-native";
import type { ChildRow, TaskRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useCallerRole, useMayChange } from "../../platform/api/useMayChange";
import { AppCard } from "../../ui/AppCard";
import { TextLink } from "../../ui/TextLink";
import { AppLoading } from "../../ui/AppLoading";
import { AppText } from "../../ui/AppText";
import { CutText } from "../../ui";
import { OverflowMenu, type OverflowMenuItem, type OverflowMenuNote } from "../../ui/OverflowMenu";
import { RelativeTime } from "../../ui/RelativeTime";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { BREAKPOINT } from "../../theme/layout";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { approvalFor, approvalObstacle, BLOCK_KEY, CHECK_WAITS, isEnded, mayDecide, mayRestart, mayRetry, mayWithdraw, approvalSource, mergesUnapproved, movesOf, openPrs, PHASE_KEY } from "./board";
import { projectLabel } from "./coordinatorCauseKey";
import type { DecisionAsk } from "./DecisionDialog";
import { workerHref } from "./desk/address";
import { Mark } from "./Mark";
import { PrChip } from "./PrChip";
import { ReviewTaskButton } from "../review/ReviewTaskButton";
import { RefusedReports } from "./RefusedReports";
import { FlowRefused, StartRefusal } from "./StartRefusal";
import { StepsLine } from "./TaskSteps";
import { useItemText } from "./useItemText";
import type { WorkerRestart } from "./useWorkerRestarts";
import { WorkerPodState } from "./WorkerPod";
import { podOnBoard } from "./worker";

/** The id of the coordinator that the runtime itself is, which no list names. */
const BUILT_IN_COORDINATOR = "implicit";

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
  /** Opens the settings of one task (#3247, FR-018), a dialog the pane holds: a card is drawn anew in another column. */
  onSettings(task: string): void;
  /** Opens its recorded plan, a dialog the pane holds too. */
  onPlan(task: TaskRow): void;
  /** Opens the list of its steps (#3061). */
  onSteps(task: string): void;
  /** The restart of its worker that is on its way or was refused (#2904). */
  restart?: WorkerRestart;
  onRestart(task: TaskRow): void;
  /** The card's menu opened or closed: the board keeps the card where it is meanwhile (#3414). */
  onMenu(task: string, open: boolean): void;
  /** The column the task has gone to while its menu is open. */
  movedTo?: string;
}

export function BoardItem({ task, coordinator, onOpenChild, onDecide, onRunFirst, onPlan, onSteps, onSettings, restart, onRestart, onMenu, movedTo }: BoardItemProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const isOwner = useCallerRole() === "owner";
  const { busy, failure, run } = useRequest();
  const snapshot = useSnapshot((s) => s.snapshot);
  const id = task.id;
  const phone = useWindowDimensions().width < BREAKPOINT;
  const own = task.coordinator === coordinator;
  const owner = own ? undefined : snapshot?.coordinators?.find((c) => c.id === task.coordinator)?.name;
  // The list leaves out the removed ones and the built-in one, which only the id tells apart (#3031).
  const removed = owner === undefined && task.coordinator !== BUILT_IN_COORDINATOR;
  const openTokenUse = useOpenTokenUse();
  const unit = task.unit ?? undefined;
  const child = unit === undefined ? undefined : snapshot?.children?.find((c) => c.unit === unit);
  const prs = unit === undefined ? [] : (snapshot?.prs ?? []).filter((p) => p.units?.includes(unit));
  const manyRepositories = new Set(prs.map((p) => p.repository)).size > 1;
  const { wait, decision, error, hold, first, lacks, holders } = useItemText()(task);
  const bounces = task.bounces ?? 0;
  const maxBounces = snapshot?.projectBoards?.find((b) => b.project === task.project)?.rules.max_ci_bounces;
  const bounceCount = maxBounces === undefined ? t("board.count", { count: bounces }) : t("board.countOfLimit", { count: bounces, limit: maxBounces });
  const blockedByDependency = (task.blocks ?? []).some((b) => b.cause === "dependency");
  const leftBy = task.go_ahead?.left_by;
  const issue = task.issue ?? undefined;
  const issueText = issue ? t("board.issue", { repository: issue.repository, number: issue.number }) : "";
  const moves = movesOf(snapshot, task);
  const move = (position: number | undefined) => position !== undefined && run(() => orchestrator.reorderQueueTask(id, position), () => {});
  const noApproval = approvalObstacle(isOwner, openPrs(snapshot, task));
  const deciding = mayDecide(task);
  const rejecting = mayDecide(task, true);
  const retrying = mayRetry(task);
  const restarting = restart !== undefined && !restart.failure;
  // Where the task merges without approval, approving is refused and taking it back would stop nothing.
  const unapproved = mergesUnapproved(snapshot?.projectBoards?.find((b) => b.project === task.project), task);
  const approvable = deciding && !unapproved;
  // A task that differs from what the board says for its project says so itself (#3247, FR-016).
  const differs = task.settings?.approval && task.settings.approval.in_force !== approvalFor(snapshot, coordinator, task.project).in_force;
  const approvalText = task.settings?.approval ? t("board.approvalFrom", { value: t(unapproved ? "board.mergesWithoutApproval" : "board.needsApproval"), source: approvalSource(t, task.settings.approval) }) : "";
  // So does one whose worker fixes failed checks otherwise than its coordinator says (#3072).
  const fixesByDefault = snapshot?.coordinators?.find((c) => c.id === task.coordinator)?.auto_fix ?? true;
  const fixesDiffer = !isEnded(task) && task.auto_fix != null && task.auto_fix.in_force !== fixesByDefault;
  // Only an owner takes back what only an owner gives.
  const withdrawable = isOwner && mayWithdraw(task) && !unapproved;
  // Every action of the card, in its one menu (3069 FR-205); what it is in stays on the card.
  const items: OverflowMenuItem[] = [];
  const action = (name: "plan" | "open" | "restart" | "up" | "down" | "cancel" | "dependency" | "approve" | "changes" | "reject" | "withdraw" | "retry" | "hold" | "resume" | "first" | "unfirst", label: MessageId, disabled: boolean, onPress: () => void, destructive = false) =>
    items.push({ id: `task-${name}-${id}`, label: t(label), disabled: busy || disabled, destructive, onPress });
  if (task.plan) action("plan", "board.plan", false, () => onPlan(task));
  if (task.steps) items.push({ id: `task-steps-${id}`, label: t("board.steps.menu"), onPress: () => onSteps(id) });
  if (child?.session) items.push({ id: `task-open-${id}`, label: t("board.worker"), onPress: () => onOpenChild(child) });
  if (mayChange && mayRestart(task)) action("restart", "board.restart.short", restarting, () => onRestart(task));
  items.push({ id: `task-tokens-${id}`, label: t("tokenUse.menu"), onPress: () => openTokenUse({ kind: "task", id }) });
  // Its own settings (#3247): an entry of the menu, no control on the card (#3519).
  if (!isEnded(task)) items.push({ id: `task-settings-${id}`, label: t("settings.open"), onPress: () => onSettings(id) });
  if (mayChange && own) {
    if (task.phase === "todo") {
      action("up", "board.up", moves.up === undefined, () => move(moves.up));
      action("down", "board.down", moves.down === undefined, () => move(moves.down));
      action("cancel", "board.cancelShort", false, () => run(() => orchestrator.cancelQueueTask(id), () => {}), true);
    }
    if (blockedByDependency) action("dependency", "board.removeDependencyShort", false, () => run(() => orchestrator.removeTaskDependency(id), () => {}));
    if (rejecting) {
      if (deciding) {
        if (approvable) action("approve", "board.approve.short", noApproval !== null, () => onDecide(task, "approve"));
        action("changes", "board.changes.short", false, () => onDecide(task, "changes"));
      }
      action("reject", "board.reject.short", false, () => onDecide(task, "reject"), true);
    }
    if (withdrawable) action("withdraw", "board.withdraw.short", false, () => run(() => orchestrator.withdrawApproval(id), () => {}));
    if (retrying) action("retry", "board.retry.short", false, () => run(() => orchestrator.retryMerge(id), () => {}));
  }
  if (mayChange && !isEnded(task)) {
    if (task.hold) action("resume", "board.hold.resume.short", false, () => run(() => orchestrator.resumeTask(id), () => {}));
    else action("hold", "board.hold.hold.short", false, () => run(() => orchestrator.holdTask(id), () => {}));
    if (!(task.first?.place === 1 && !task.first.lacks)) action("first", "board.first.run.short", false, () => onRunFirst(task));
    if (task.first) action("unfirst", "board.first.clear.short", false, () => run(() => orchestrator.clearTaskFirst(id), () => {}));
  }
  // A card that moved under its open menu keeps the entries in their places (#3414): one that is no
  // longer offered is disabled, so that no other slides under the pointer, and a note under them says
  // where the card went.
  const opened = useRef(items);
  if (movedTo === undefined) opened.current = items;
  const shown: (OverflowMenuItem | OverflowMenuNote)[] =
    movedTo === undefined
      ? items
      : [
          ...opened.current.map((was) => items.find((now) => now.id === was.id) ?? { ...was, disabled: true }),
          ...items.filter((now) => !opened.current.some((was) => was.id === now.id)),
          { id: `task-menu-${id}-note`, note: t("board.cardMoved", { column: movedTo }), divider: true, wraps: true },
        ];
  return (
    <AppCard testID={`task-${id}`} label={task.title} padding="sm" gap="xs">
      <View style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.xs }}>
        <View style={{ flex: 1, minWidth: 0 }}>
          {child?.session ? (
            <TextLink title label={task.title} href={workerHref(child.coordinator, child.unit)} testID={`task-title-${id}`} onPress={() => onOpenChild(child)} />
          ) : (
            <AppText role="bodyStrong" testID={`task-title-${id}`}>
              {task.title}
            </AppText>
          )}
        </View>
        {/* The card's icons, in one small row (#3519). */}
        <ReviewTaskButton task={id} compact={!phone} />
        {items.length > 0 ? <OverflowMenu label={t("board.actions", { title: task.title })} items={shown} compact={!phone} testID={`task-menu-${id}`} onOpenChange={(open) => onMenu(id, open)} /> : null}
      </View>
      {isEnded(task) ? (
        <AppText role="labelMedium" testID={`task-ending-${id}`}>
          {t(PHASE_KEY[task.phase])}
        </AppText>
      ) : null}
      {own ? null : (
        <AppText role="caption" tone="muted" testID={`task-coordinator-${id}`}>
          {removed ? t("board.removedCoordinator") : t("board.otherCoordinator", { name: owner ?? t("board.unknownCoordinator") })}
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
        <RelativeTime at={task.phase_since * 1000} tone="muted" testID={`task-since-${id}`} />
      </View>
      {hold ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.xs }}>
          <Mark testID={`task-hold-mark-${id}`} icon="pause-circle-outline" text={hold} />
          <RelativeTime at={task.hold!.since * 1000} tone="muted" testID={`task-hold-since-${id}`} />
        </View>
      ) : null}
      {task.hold?.stopping ? <Mark testID={`task-hold-stopping-${id}`} icon="timer-sand" text={t("board.hold.stopping")} /> : null}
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
          text={t("board.blocked", { cause: b.cause === "go_ahead" && leftBy ? t("board.block.goAheadLeft", { name: leftBy }) : b.detail ? `${t(BLOCK_KEY[b.cause])} (${b.detail})` : t(BLOCK_KEY[b.cause]) })}
        />
      ))}
      {task.slot_released ? <Mark testID={`task-released-${id}`} icon="map-marker-off-outline" text={t("board.released.mark")} /> : null}
      {restarting ? <AppLoading testID={`task-restarting-${id}`} label={t("board.restart.busy")} /> : null}
      {restart?.failure ? (
        <AppText accessibilityRole="alert" role="caption" tone="danger" testID={`task-restart-failure-${id}`}>
          {t(restart.failure)}
        </AppText>
      ) : null}
      {task.start_refusal ? <StartRefusal task={id} refusal={task.start_refusal} /> : null}
      {task.flow_refusal ? <FlowRefused task={id} refusal={task.flow_refusal} /> : null}
      {task.steps && !isEnded(task) ? <StepsLine task={id} steps={task.steps} /> : null}
      <RefusedReports task={task} />
      <WorkerPodState pod={podOnBoard(task)} ended={task.pod ? null : task.start_cause} testID={`task-pod-${id}`} />
      {bounces > 0 ? <Mark testID={`task-bounces-${id}`} icon="undo-variant" text={t("board.bounces", { count: bounceCount })} /> : null}
      {task.returning ? <Mark testID={`task-returning-${id}`} icon="arrow-u-left-top" text={t("board.returning")} /> : null}
      {differs ? (
        <Mark testID={`task-approval-${id}`} icon={unapproved ? "shield-off-outline" : "shield-check-outline"} text={approvalText} />
      ) : null}
      {fixesDiffer ? <Mark testID={`task-auto-fix-mark-${id}`} icon="wrench-outline" text={t(task.auto_fix!.in_force ? "task.settings.autoFix.on" : "task.settings.autoFix.off")} /> : null}
      {task.merged_without_approval ? <Mark testID={`task-unapproved-${id}`} icon="shield-alert-outline" tone="danger" text={t("board.mergedWithoutApproval")} /> : null}
      {task.handoff ? (
        <Mark
          testID={`task-handoff-${id}`}
          icon="clipboard-check-outline"
          text={t("board.handoff.answers", { merged: task.handoff.prs_merged ? "yes" : "no", issue: task.handoff.issue })}
        />
      ) : null}
      {(task.handoff?.changes_needed ?? []).map((change, at) => (
        <Mark key={`change-${at}`} testID={`task-handoff-change-${id}-${at}`} icon="pencil-outline" text={t("board.handoff.change", { text: change })} />
      ))}
      {(task.handoff?.remaining ?? []).map((left, at) => (
        <Mark key={`left-${at}`} testID={`task-handoff-left-${id}-${at}`} icon="alert-circle-outline" text={t("board.handoff.left", { text: left })} />
      ))}
      {task.handoff_missing ? <Mark testID={`task-handoff-missing-${id}`} icon="alert-circle-outline" text={t("board.handoff.missing")} /> : null}
      {decision ? <Mark testID={`task-decision-${id}`} icon="account-check-outline" text={decision} /> : null}
      {task.decision?.merging ? <Mark testID={`task-merging-${id}`} icon="source-merge" text={t("board.merging")} /> : null}
      {task.phase === "review_ship" && task.review_overdue ? <Mark testID={`task-overdue-${id}`} icon="bell-outline" text={t("board.overdue")} /> : null}
      {task.waits_since != null && !lacks && !task.blocks?.length ? <Mark testID={`task-resumed-${id}`} icon="timer-sand" text={t("board.hold.waits")} /> : null}
      {wait && (!task.hold || CHECK_WAITS.has(task.waiting!.cause)) ? <Mark testID={`task-wait-${id}`} icon="timer-sand" text={wait} /> : null}
      {error ? <Mark testID={`task-decision-error-${id}`} icon="alert-circle-outline" text={error} /> : null}
      {task.parked ? <Mark testID={`task-parked-${id}`} icon="sleep" text={t("board.parked")} /> : null}
      {task.fast_path ? <Mark testID={`task-fast-path-${id}`} icon="fast-forward" text={t("board.fastPath")} /> : null}
      {task.plan?.post_error ? <Mark testID={`task-plan-unposted-${id}`} icon="comment-alert-outline" text={t("board.planNotPosted")} /> : null}
      {prs.map((p) => (
        <View key={p.key} style={{ gap: spacing.xs, alignItems: "flex-start", maxWidth: "100%" }}>
          {manyRepositories ? (
            <CutText role="caption" tone="muted" testID={`task-pr-repo-${id}-${p.number}`}>
              {p.repository}
            </CutText>
          ) : null}
          <PrChip short="state" label={projectLabel(p.project, snapshot?.projects)} repository={p.repository} number={p.number} pr={p} testID={`task-pr-${id}-${p.number}`} />
        </View>
      ))}
      {mayChange && own && approvable && noApproval ? (
        <AppText role="caption" tone="muted" testID={`task-approve-why-${id}`}>
          {t(noApproval)}
        </AppText>
      ) : null}
      {failure ? (
        <AppText accessibilityRole="alert" role="caption" tone="danger" testID={`task-failure-${id}`}>
          {t(failure)}
        </AppText>
      ) : null}
    </AppCard>
  );
}
