// A project's board as the page shows it (#2814, FR-050, FR-051): the columns, their counts and what
// each item waits for, from the feed's `tasks` and `projectBoards`. The only place in the client that
// counts, by `holds_slot`: an item paused for the task it comes after holds none (FR-019).
import type { BlockCause, DecidedHead, FirstLacks, FirstRoom, FlowUnread, FullRoom, Outside, PrRow, ProjectBoard, SettingInForce, Snapshot, TaskPhase, TaskRow, TokenReason, WaitCause } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import type { useT } from "../../i18n/IntlProvider";

/** The columns, in board order. `done` also holds the other endings. */
export const COLUMNS = ["todo", "plan", "implement", "ci", "review_ship", "handoff", "done"] as const;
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
  /** The items whose worker is dead for too long to hold a slot (#2904). */
  released: number;
  /** The items on hold, which hold no slot either (#2956). */
  onHold: number;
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
    const onHold = items.filter((t) => t.hold).length;
    if (id === "todo" || id === "done") return { id, items, count: items.length, paused: 0, released: 0, onHold };
    const count = items.filter((t) => t.holds_slot).length;
    const released = items.filter((t) => t.slot_released).length;
    // HANDOFF has no limit (#3159).
    const limit = id === "handoff" ? undefined : limits?.[id];
    const mark = limit === undefined || count < limit ? undefined : count > limit ? "over" : "full";
    return { id, items, count, paused: items.length - count - released - onHold, released, onHold, ...(limit === undefined ? {} : { limit }), ...(mark ? { mark } : {}) };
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

/**
 * The pull requests a decision about an item is about (FR-042): of the latest one of each repository, those
 * that are open. An older one that was left open counts for nothing, as in the orchestrator's `latest`.
 */
export function openPrs(snapshot: Pick<Snapshot, "prs"> | null | undefined, task: TaskRow): PrRow[] {
  const unit = task.unit ?? undefined;
  if (unit === undefined) return [];
  const latest = new Map<string, PrRow>();
  for (const p of snapshot?.prs ?? []) if (p.units?.includes(unit) && p.number > (latest.get(p.repository)?.number ?? 0)) latest.set(p.repository, p);
  return [...latest.values()].filter((p) => p.state === "open").sort((a, b) => a.key.localeCompare(b.key));
}

/** The commits a decision names. */
export const headsOf = (prs: readonly PrRow[]): DecidedHead[] => prs.map((p) => ({ repository: p.repository, number: p.number, head: p.head_full ?? "" }));

/** What holds for `coordinator` in `project`: its own value, else the project's (#3247, FR-016). */
export function approvalFor(snapshot: Pick<Snapshot, "coordinators" | "projectBoards"> | null | undefined, coordinator: string, project: string): SettingInForce {
  const set = snapshot?.coordinators?.find((c) => c.id === coordinator)?.settings?.approval;
  const own = set?.projects.find((p) => p.project === project);
  if (own) return own;
  // Its value also holds for a project it no longer selects and still has tasks in.
  if (set?.value) return { in_force: set.value, source: { level: "coordinator" } };
  const required = snapshot?.projectBoards?.find((b) => b.project === project)?.require_approval !== false;
  return { in_force: required ? "required" : "not_required", source: { level: "project", id: project } };
}

/** The words for where an approval comes from (#3247, FR-019). */
export const approvalSource = (t: ReturnType<typeof useT>, { source }: Pick<SettingInForce, "source">): string =>
  source.level === "linked_task"
    ? t("task.settings.source.linkedTask", { name: source.name })
    : t(source.level === "task" ? "task.settings.source.task" : source.level === "coordinator" ? "coordinatorSettings.source.coordinator" : source.level === "installation" ? "coordinatorSettings.source.installation" : "coordinatorSettings.source.project");

/** Whether `task` merges without approval: the value in force for it, the project's where it has none. */
export const mergesUnapproved = (board: ProjectBoard | undefined, task: TaskRow): boolean =>
  task.settings?.approval ? task.settings.approval.in_force === "not_required" : board?.require_approval === false;

/** Why `prs` cannot be approved by this caller, in words; null when they can (FR-041, FR-042). */
export const approvalObstacle = (isOwner: boolean, prs: readonly PrRow[]): MessageId | null =>
  !isOwner ? "board.approve.ownerOnly" : prs.length === 0 ? "board.approve.noPr" : prs.some((p) => !p.head_full) ? "board.approve.unread" : null;

/**
 * Whether a later decision is refused (FR-041): an approval holds, the runtime's own merge is under way, or
 * the changes asked for in this stay wait for a place in IMPLEMENT.
 */
const isDecided = ({ decision, phase_since }: TaskRow): boolean =>
  decision?.kind === "approve" || (decision?.kind === "auto" && decision.merging) || (decision?.kind === "changes" && decision.at >= phase_since);

/**
 * Whether a user can decide about it now. Changes asked for in an earlier stay do not stand in the way.
 * One on hold is only rejected (#2956).
 */
export const mayDecide = (task: TaskRow, rejects = false): boolean => task.phase === "review_ship" && !isDecided(task) && (rejects || !task.hold);

/** Whether its approval can still be taken back (#3158): no merge of it is under way. */
export const mayWithdraw = (task: TaskRow): boolean => task.phase === "review_ship" && task.decision?.kind === "approve" && !task.decision.merging;

/**
 * Whether trying the merge again can help: GitHub refused it, or a request about it failed (FR-044). The
 * request may be the read of a merge that was sent, which is under way until then.
 */
export const mayRetry = (task: TaskRow): boolean =>
  task.phase === "review_ship" &&
  !task.hold &&
  (task.decision?.kind === "approve" || task.decision?.kind === "auto") &&
  (!!task.decision.error || (!task.decision.merging && task.waiting?.cause === "merge_refused"));

/** Whether the card offers to restart its worker (#2904 FR-013): it failed or stopped, and a resume would not start it. */
export const mayRestart = (task: TaskRow): boolean =>
  task.unit != null && !isEnded(task) && !task.hold && (task.blocks ?? []).some((b) => b.cause === "worker_failed" || b.cause === "worker_stopped");

/** The items of `coordinator`, or of all, that wait in REVIEW/SHIP longer than the reminder time, oldest first (FR-046). */
export function overdueItems(snapshot: Pick<Snapshot, "tasks"> | null | undefined, coordinator?: string): TaskRow[] {
  return (snapshot?.tasks ?? [])
    .filter((t) => t.phase === "review_ship" && !!t.review_overdue && (coordinator === undefined || t.coordinator === coordinator))
    .sort((a, b) => a.phase_since - b.phase_since);
}

/** The places of each full kind of room that are still short once `picks` are on hold (#2956 FR-019). */
export const stillShort = (room: Pick<FirstRoom, "full" | "takers">, picks: ReadonlySet<string>): FullRoom[] =>
  room.full.flatMap((full, at) => {
    const short = full.short - room.takers.filter((t) => picks.has(t.task) && t.frees.includes(at)).length;
    return short > 0 ? [{ ...full, short }] : [];
  });

/** What a first task waits for (#2956 FR-018); its room is named kind by kind. */
export const LACKS_KEY: Record<Exclude<FirstLacks["cause"], "room" | "no_space">, MessageId> = {
  dependency: "board.first.lacks.dependency",
  blocked: "board.first.lacks.blocked",
  coordinator_stopped: "board.first.lacks.coordinatorStopped",
  start_failed: "board.first.lacks.startFailed",
  coordinator_first: "board.first.lacks.coordinatorFirst",
  unreachable: "board.first.lacks.unreachable",
};

/** What has places and is no task on the board. */
export const OUTSIDE_KEY: Record<Outside, MessageId> = {
  user_sessions: "board.first.outside.userSessions",
  coordinators: "board.first.outside.coordinators",
  other_workers: "board.first.outside.otherWorkers",
  kept_pods: "board.first.outside.keptPods",
  unreachable: "board.first.outside.unreachable",
};

export const PHASE_KEY: Record<TaskPhase, MessageId> = {
  todo: "board.phase.todo",
  plan: "board.phase.plan",
  implement: "board.phase.implement",
  ci: "board.phase.ci",
  review_ship: "board.phase.reviewShip",
  handoff: "board.phase.handoff",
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
  unreachable: "board.block.unreachable",
  waiting_for_room: "board.block.waitingForRoom",
  go_ahead: "board.block.goAhead",
};

/** Why a repository's token does not let its worker push, after a refused start (#2816 FR-018). */
export const TOKEN_REASON_KEY: Record<TokenReason, MessageId> = {
  none: "board.refusal.token.none",
  unsaved: "board.refusal.token.unsaved",
  ambiguous: "board.refusal.token.ambiguous",
  rejected: "board.refusal.token.rejected",
  cannot_push: "board.refusal.token.cannotPush",
};

/** What stood in the way when a project's flow could not be read or checked (#3060 FR-023). */
export const FLOW_UNREAD_KEY: Record<FlowUnread, MessageId> = {
  not_on_github: "board.flowRefusal.unread.notOnGithub",
  no_answer: "board.flowRefusal.unread.noAnswer",
  refused: "board.flowRefusal.unread.refused",
  not_found: "board.flowRefusal.unread.notFound",
  labels_unread: "board.flowRefusal.unread.labelsUnread",
  check_failed: "board.flowRefusal.unread.checkFailed",
  still_being_read: "board.flowRefusal.unread.stillBeingRead",
};

/** What the checks of an item say. An item on hold shows it too; for room it does not wait (#2956 FR-008). */
export const CHECK_WAITS: ReadonlySet<WaitCause["cause"]> = new Set(["checks", "no_checks", "checks_failed", "github_unreadable"]);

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
  on_hold_dependency: "board.wait.onHoldDependency",
  draft: "board.wait.draft",
};
