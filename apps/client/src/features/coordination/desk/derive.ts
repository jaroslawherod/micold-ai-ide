// What the desk's parts show, derived from the snapshot (#2989, data-model.md): the waiting items, the
// workers' summary and titles, and the queue.
import type { ChildRow, Project, QuestionRow, Snapshot, TaskRow } from "@micold/protocol";
import { overdueItems } from "../board";
import { isFinished, needsYouQuestions, restsOnHold, usersWorkers } from "../child";
import { projectLabel } from "../coordinatorCauseKey";
import { isUsers } from "../worker";

export type WaitingItem = { kind: "question"; id: string; question: QuestionRow } | { kind: "overdue"; id: string; task: TaskRow };

export interface NeedsYouItems {
  /** The cards, in order: questions, then items overdue in review, each oldest first (FR-009). */
  items: WaitingItem[];
  /** Listed by their rows after the cards. */
  workers: ChildRow[];
  /** Questions whose asker has stopped, oldest first; not counted. */
  gone: QuestionRow[];
  /** What the badge counts: the items and the workers. */
  count: number;
}

export function needsYouItems(snapshot: Pick<Snapshot, "questions" | "coordinators" | "tasks" | "children"> | null | undefined, coordinator: string): NeedsYouItems {
  const items: WaitingItem[] = [
    ...needsYouQuestions(snapshot, coordinator).map((question) => ({ kind: "question" as const, id: question.request_id, question })),
    ...overdueItems(snapshot, coordinator).map((task) => ({ kind: "overdue" as const, id: task.id, task })),
  ];
  const gone = (snapshot?.questions ?? []).filter((q) => q.coordinator === coordinator && q.status === "asker_gone").sort((a, b) => a.created_at - b.created_at);
  const workers = usersWorkers(snapshot?.children, coordinator);
  return { items, workers, gone, count: items.length + workers.length };
}

export interface QueuedTask {
  task: TaskRow;
  first: boolean;
  hold: boolean;
  blocked: boolean;
}

/** The coordinator's tasks still in To do, in the order they are to be taken (FR-011). */
export function queueOf(snapshot: Pick<Snapshot, "tasks"> | null | undefined, coordinator: string): QueuedTask[] {
  const place = (t: TaskRow) => t.first?.place ?? Infinity;
  return (snapshot?.tasks ?? [])
    .filter((t) => t.coordinator === coordinator && t.phase === "todo")
    .sort((a, b) => (place(a) === place(b) ? a.position - b.position : place(a) - place(b)))
    .map((task) => ({ task, first: !!task.first, hold: !!task.hold, blocked: !!task.blocks?.length }));
}

const unfinished = (snapshot: Pick<Snapshot, "children"> | null | undefined, coordinator: string): ChildRow[] =>
  (snapshot?.children ?? []).filter((c) => c.coordinator === coordinator && !isFinished(c));

/** How many of the coordinator's workers are not finished (FR-004). */
export const unfinishedWorkers = (snapshot: Pick<Snapshot, "children"> | null | undefined, coordinator: string): number => unfinished(snapshot, coordinator).length;

export interface WorkersSummary {
  /** The coordinator has a worker, finished or not: the row is shown. */
  any: boolean;
  /** Workers not finished; of them, each counted once: */
  total: number;
  waiting: number;
  ready: number;
  working: number;
}

/** The phone's row (FR-018). */
export function workersSummary(snapshot: Pick<Snapshot, "children" | "tasks"> | null | undefined, coordinator: string): WorkersSummary {
  const live = unfinished(snapshot, coordinator);
  const waits = (c: ChildRow) => c.state === "waiting_on_user" || isUsers(c.pod);
  const rest = live.filter((c) => !waits(c));
  return {
    any: (snapshot?.children ?? []).some((c) => c.coordinator === coordinator),
    total: live.length,
    waiting: live.length - rest.length,
    ready: rest.filter((c) => c.state === "ready_for_review").length,
    working: rest.filter((c) => c.state === "working" && !restsOnHold(c, snapshot?.tasks?.find((t) => t.unit === c.unit))).length,
  };
}

/** A worker's title: its task's, else its project's name (US2 s4). */
export function workerTitle(child: ChildRow, tasks: readonly TaskRow[] | undefined, projects: readonly Project[] | undefined): string {
  return tasks?.find((t) => t.unit === child.unit)?.title ?? projectLabel(child.project, projects as Project[] | undefined);
}
