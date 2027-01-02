// The way to a task's changes and to feedback for its worker (#3178), beside a pull request's link and
// on every started task: an icon button that opens the Changes view of the worker's worktree. Nothing
// for a task that has not started or has ended, or whose worker's session is not listed.
import React from "react";
import { useRouter } from "expo-router";
import type { Snapshot } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { IconAction } from "../../ui/IconAction";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

/** The phases without a worker to review. */
const NOT_REVIEWED: readonly string[] = ["todo", "done", "failed", "cancelled", "rejected"];

export interface ReviewTaskButtonProps {
  /** The task's id; else the task of `unit`. */
  task?: string;
  unit?: string;
  /** Called before the view opens, to close a dialog over it. */
  onOpen?(): void;
}

/** The task with a review button, of the id `task` or else of `unit`, and its worker's location. */
export function reviewTarget(snapshot: Pick<Snapshot, "tasks" | "sessions"> | null | undefined, task?: string, unit?: string) {
  const row = snapshot?.tasks?.find((x) => (task !== undefined ? x.id === task : unit !== undefined && x.unit === unit));
  if (!row?.session || NOT_REVIEWED.includes(row.phase)) return null;
  const location = snapshot?.sessions.find((s) => s.id === row.session)?.locationId;
  return location ? { row, location } : null;
}

/** What the button of `task`, or of the task of `unit`, does; null where there is none. For a place in
 * a dialog, which renders outside the providers and so takes the button's parts from outside it. */
export function useReviewTask({ task, unit, onOpen }: ReviewTaskButtonProps) {
  const t = useT();
  const router = useRouter();
  const snapshot = useSnapshot((s) => s.snapshot);
  const found = reviewTarget(snapshot, task, unit);
  if (!found) return null;
  const { row, location } = found;
  return {
    label: t("review.task.open"),
    testID: `review-task-${row.id}`,
    onPress: () => {
      onOpen?.();
      router.push({ pathname: "/sessions", params: { changes: location, task: row.id } } as never);
    },
  };
}

export type ReviewTaskAction = NonNullable<ReturnType<typeof useReviewTask>>;

export const ReviewTaskIcon = (action: ReviewTaskAction & { compact?: boolean }) => <IconAction icon="file-compare" {...action} />;

export function ReviewTaskButton({ compact, ...props }: ReviewTaskButtonProps & { compact?: boolean }) {
  const action = useReviewTask(props);
  return action ? <ReviewTaskIcon {...action} compact={compact} /> : null;
}
