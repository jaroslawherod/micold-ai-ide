// A coordinator's queue (#2778 M5, US10, FR-064, FR-065): its tasks in position order with state,
// the blocked cause and the task each waits for. The user moves a queued or blocked task up or down
// and cancels it; nothing here starts a task (the coordinator does, with start_task). The feed
// carries every change.
import React from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { Snapshot, TaskRow } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useMayChange } from "../../api/useMayChange";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../projects/useRequest";
import { useSnapshot } from "../sidebar/SnapshotProvider";

/** `coordinator`'s tasks in position order; ties keep the feed's order, which is the orchestrator's. */
export function queueOf(snapshot: Snapshot | null | undefined, coordinator: string): TaskRow[] {
  return (snapshot?.tasks ?? [])
    .filter((t) => t.coordinator === coordinator)
    .slice()
    .sort((a, b) => a.position - b.position);
}

/** Whether `task` still counts in the queue's order: the orchestrator's `position` counts these only. */
const unfinished = (task: TaskRow): boolean => task.state === "queued" || task.state === "blocked" || task.state === "running";

/** The message of a blocked task's cause (data-model.md, *Task*). */
export const causeKey = (cause: string): MessageId =>
  cause === "project_unselected"
    ? "queue.cause.projectUnselected"
    : cause === "project_removed"
      ? "queue.cause.projectRemoved"
      : "queue.cause.dependency";

/** Whether the user may move or cancel `task` (FR-065): `queued` or `blocked` only. */
export const editable = (task: TaskRow): boolean => task.state === "queued" || task.state === "blocked";

export function QueuePane({ coordinator }: { coordinator: string }) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const tasks = queueOf(snapshot, coordinator);
  return (
    <View testID="coordinator-queue" role="region" accessibilityLabel={t("queue.title")} style={{ gap: spacing.sm }}>
      <Text variant="titleMedium" role="heading" aria-level={2}>
        {t("queue.title")}
      </Text>
      <Text variant="bodySmall">{t("queue.hint")}</Text>
      {tasks.length === 0 ? (
        <Text variant="bodySmall" testID="queue-empty">
          {t("queue.empty")}
        </Text>
      ) : null}
      {tasks.map((task, at) => (
        <TaskCard key={task.id} task={task} at={at} tasks={tasks} />
      ))}
    </View>
  );
}

function TaskCard({ task, at, tasks }: { task: TaskRow; at: number; tasks: TaskRow[] }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { busy, failure, run } = useRequest();
  const state = t(`queue.state.${task.state}` as MessageId);
  const after = task.after ? tasks.find((x) => x.id === task.after) : undefined;
  // A move names a place among the unfinished tasks, as the orchestrator counts it (FR-065).
  const order = tasks.filter(unfinished);
  const place = order.findIndex((x) => x.id === task.id);
  const move = (position: number) => run(() => orchestrator.reorderQueueTask(task.id, position), () => {});
  return (
    <View testID={`task-${task.id}`} accessibilityLabel={task.title} style={{ gap: spacing.xs, paddingVertical: spacing.xs }}>
      <Text variant="bodyLarge" testID={`task-row-${task.id}`}>
        {t("queue.row", { position: at + 1, title: task.title, state })}
      </Text>
      {task.state === "blocked" && task.cause ? (
        <Text variant="bodySmall" testID={`task-cause-${task.id}`}>
          {t("queue.blockedBecause", { cause: t(causeKey(task.cause)) })}
        </Text>
      ) : null}
      {task.after ? (
        <Text variant="bodySmall" testID={`task-after-${task.id}`}>
          {t("queue.after", { title: after?.title ?? task.after })}
        </Text>
      ) : null}
      {mayChange && editable(task) ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
          <Button
            mode="outlined"
            compact
            disabled={busy || place <= 0}
            testID={`task-up-${task.id}`}
            accessibilityLabel={t("queue.moveUp", { title: task.title })}
            onPress={() => move(place - 1)}
          >
            {t("queue.up")}
          </Button>
          <Button
            mode="outlined"
            compact
            disabled={busy || place === order.length - 1}
            testID={`task-down-${task.id}`}
            accessibilityLabel={t("queue.moveDown", { title: task.title })}
            onPress={() => move(place + 1)}
          >
            {t("queue.down")}
          </Button>
          <Button
            mode="outlined"
            compact
            disabled={busy}
            testID={`task-cancel-${task.id}`}
            accessibilityLabel={t("queue.cancel", { title: task.title })}
            onPress={() => run(() => orchestrator.cancelQueueTask(task.id), () => {})}
          >
            {t("queue.cancelShort")}
          </Button>
        </View>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`task-failure-${task.id}`}>
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
}
