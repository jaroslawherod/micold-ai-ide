// A project's board as the page shows it (#2814, FR-050, FR-051): the columns, their counts and what
// each item waits for, from the feed's `tasks` and `projectBoards`. The only place in the client that
// counts, by `holds_slot`: an item paused for the task it comes after holds none (FR-019).
import type { BlockCause, DecidedHead, PrRow, ProjectBoard, Snapshot, TaskPhase, TaskRow, WaitCause } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";

/** The columns, in board order. `done` also holds the other endings. */
export const COLUMNS = ["todo", "plan", "implement", "ci", "review_ship", "done"] as const;
export type ColumnId = (typeof COLUMNS)[number];

export interface BoardColumnView {
  id: ColumnId;
  items: TaskRow[];
  /** The items that count: those that hold a slot; in TODO and DONE, all. */
  count: number;
  /** Absent for a column without a limit, and until the project's board row is in the snapshot. */
  limit?: number;
  /** The items paused for the task they come after, which hold no slot. */
  paused: number;
  mark?: "full" | "over";
}

const ENDINGS: ReadonlySet<TaskPhase> = new Set<TaskPhase>(["done", "failed", "cancelled", "rejected"]);

export const isEnded = (task: TaskRow): boolean => ENDINGS.has(task.phase);

const columnOf = (task: TaskRow): ColumnId => (isEnded(task) ? "done" : (task.phase as ColumnId));

/** The board of `project`: TODO in queue order with `coordinator`'s own items first, a phase oldest first, DONE newest first. */
export function boardOf(snapshot: Pick<Snapshot, "tasks" | "projectBoards"> | null | undefined, project: string, coordinator: string): BoardColumnView[] {
  const limits = snapshot?.projectBoards?.find((b) => b.project === project)?.limits;
  const tasks = (snapshot?.tasks ?? []).filter((t) => t.project === project);
  const other = (t: TaskRow) => (t.coordinator === coordinator ? 0 : 1);
  return COLUMNS.map((id) => {
    const items = tasks.filter((t) => columnOf(t) === id);
    if (id === "todo") items.sort((a, b) => other(a) - other(b) || a.coordinator.localeCompare(b.coordinator) || a.position - b.position);
    else items.sort((a, b) => (id === "done" ? b.phase_since - a.phase_since : a.phase_since - b.phase_since));
    if (id === "todo" || id === "done") return { id, items, count: items.length, paused: 0 };
    const count = items.filter((t) => t.holds_slot).length;
    const limit = limits?.[id];
    const mark = limit === undefined || count < limit ? undefined : count > limit ? "over" : "full";
    return { id, items, count, paused: items.length - count, ...(limit === undefined ? {} : { limit }), ...(mark ? { mark } : {}) };
  });
}

/** The projects the page shows a board for: the selected ones, then those that still hold an item of this coordinator (FR-050). */
export function boardProjects(snapshot: Pick<Snapshot, "tasks"> | null | undefined, coordinator: string, selected: readonly string[]): string[] {
  const held = (snapshot?.tasks ?? []).filter((t) => t.coordinator === coordinator && !isEnded(t)).map((t) => t.project);
  return [...new Set([...selected, ...held])];
}

/** How many items count in PLAN and IMPLEMENT over all projects, against the cap; null while it is not reached (FR-015). */
export function reachedCap(snapshot: Pick<Snapshot, "tasks" | "projectBoards"> | null | undefined, board: ProjectBoard | undefined): { count: number; limit: number } | null {
  if (!board) return null;
  const count = (snapshot?.tasks ?? []).filter((t) => t.holds_slot && (t.phase === "plan" || t.phase === "implement")).length;
  return count >= board.global_cap ? { count, limit: board.global_cap } : null;
}

/**
 * The positions that move `task` one place up or down among the waiting items of its queue in this
 * project; absent at an end. A position counts all unfinished tasks of the queue, in every phase and
 * project, as the orchestrator does (#2778 FR-065).
 */
export function movesOf(snapshot: Pick<Snapshot, "tasks"> | null | undefined, task: TaskRow): { up?: number; down?: number } {
  const queue = (snapshot?.tasks ?? []).filter((t) => t.coordinator === task.coordinator && !isEnded(t)).sort((a, b) => a.position - b.position);
  const waiting = queue.filter((t) => t.project === task.project && t.phase === "todo");
  const at = waiting.findIndex((t) => t.id === task.id);
  const place = (neighbour: TaskRow | undefined) => (neighbour ? queue.indexOf(neighbour) : undefined);
  const up = at > 0 ? place(waiting[at - 1]) : undefined;
  const down = at >= 0 ? place(waiting[at + 1]) : undefined;
  return { ...(up === undefined ? {} : { up }), ...(down === undefined ? {} : { down }) };
}

/** The longest note of a decision, in bytes (FR-041). */
export const NOTE_MAX_BYTES = 16 * 1024;

/** The open pull requests of an item: the ones a decision is about (FR-042). */
export function openPrs(snapshot: Pick<Snapshot, "prs"> | null | undefined, task: TaskRow): PrRow[] {
  const unit = task.unit ?? undefined;
  return unit === undefined ? [] : (snapshot?.prs ?? []).filter((p) => p.state === "open" && p.units?.includes(unit)).sort((a, b) => a.key.localeCompare(b.key));
}

/** The commits a decision names. */
export const headsOf = (prs: readonly PrRow[]): DecidedHead[] => prs.map((p) => ({ repository: p.repository, number: p.number, head: p.head_full ?? "" }));

/** Whether an approval holds, or the runtime's own merge is under way: a later decision is refused then (FR-041). */
const isDecided = ({ decision }: TaskRow): boolean => decision?.kind === "approve" || (decision?.kind === "auto" && decision.merging);

/** Whether a user can decide about it now. Changes asked for in an earlier stay do not stand in the way. */
export const mayDecide = (task: TaskRow): boolean => task.phase === "review_ship" && !isDecided(task);

/** Whether trying the merge again can help: GitHub refused it, or a request about it failed (FR-044). */
export const mayRetry = (task: TaskRow): boolean =>
  task.phase === "review_ship" &&
  (task.decision?.kind === "approve" || task.decision?.kind === "auto") &&
  !task.decision.merging &&
  (task.waiting?.cause === "merge_refused" || !!task.decision.error);

/** The items of `coordinator`, or of all, that wait in REVIEW/SHIP longer than the reminder time, oldest first (FR-046). */
export function overdueItems(snapshot: Pick<Snapshot, "tasks"> | null | undefined, coordinator?: string): TaskRow[] {
  return (snapshot?.tasks ?? [])
    .filter((t) => t.phase === "review_ship" && !!t.review_overdue && (coordinator === undefined || t.coordinator === coordinator))
    .sort((a, b) => a.phase_since - b.phase_since);
}

export const PHASE_KEY: Record<TaskPhase, MessageId> = {
  todo: "board.phase.todo",
  plan: "board.phase.plan",
  implement: "board.phase.implement",
  ci: "board.phase.ci",
  review_ship: "board.phase.reviewShip",
  done: "board.phase.done",
  failed: "board.phase.failed",
  cancelled: "board.phase.cancelled",
  rejected: "board.phase.rejected",
};

export const BLOCK_KEY: Record<BlockCause, MessageId> = {
  question: "board.block.question",
  dependency: "board.block.dependency",
  project_unselected: "board.block.projectUnselected",
  project_removed: "board.block.projectRemoved",
  bounce_limit: "board.block.bounceLimit",
  worker_failed: "board.block.workerFailed",
  worker_stopped: "board.block.workerStopped",
  workspace_lost: "board.block.workspaceLost",
  pr_closed: "board.block.prClosed",
};

/** The message of what an item waits for. `github_unreadable` reads the reason's own text (`ciReasonKey`). */
export const WAIT_KEY: Record<Exclude<WaitCause["cause"], "github_unreadable">, MessageId> = {
  phase: "board.wait.phase",
  checks: "board.wait.checks",
  no_checks: "board.wait.noChecks",
  checks_failed: "board.wait.checksFailed",
  dependency: "board.wait.dependency",
  machine: "board.wait.machine",
  decision: "board.wait.decision",
  github_review: "board.wait.githubReview",
  github_rule: "board.wait.githubRule",
  merge_refused: "board.wait.mergeRefused",
  draft: "board.wait.draft",
};
