// A coordinator's children and questions as the pages show them (#2778 M4, FR-021, FR-024, FR-032,
// FR-044): the feed keeps its own order (`order.ts` never moves a row), so the orders the spec asks
// for are applied here, when a view selects.
import type { MessageId } from "../../i18n/catalog";
import type {
  ChildRow,
  ChildState,
  CoordinatorView,
  QuestionRow,
  Session,
  Snapshot,
  TaskRow,
} from "@micold/protocol";
import type { StateTone } from "../../ui/StateMark";
import { overdueItems } from "./board";
import { isOffered, isUsers } from "./worker";

/** Children the user must act on come first. */
const NEEDS_USER: ReadonlySet<ChildState> = new Set<ChildState>([
  "waiting_on_user",
  "ready_for_review",
]);

/** Finished children sit at the end, greyed and collapsible (FR-024). */
export const isFinished = (c: ChildRow): boolean => c.state === "done" && !isOffered(c.pod);

/**
 * A coordinator's children in page order (FR-021): needing the user first, then by last activity,
 * newest first; finished ones last. Ties keep the feed's order.
 */
export function sortChildren(
  children: readonly ChildRow[],
  coordinator?: string,
): ChildRow[] {
  const rank = (c: ChildRow) =>
    NEEDS_USER.has(c.state) || isOffered(c.pod) ? 0 : isFinished(c) ? 2 : 1;
  return children
    .filter((c) => coordinator === undefined || c.coordinator === coordinator)
    .map((c, at) => ({ c, at }))
    .sort(
      (a, b) =>
        rank(a.c) - rank(b.c) ||
        b.c.last_activity - a.c.last_activity ||
        a.at - b.at,
    )
    .map(({ c }) => c);
}

/** The i18n key of a child's state (FR-025). */
const STATE_KEY: Record<ChildState, MessageId> = {
  working: "child.state.working",
  waiting_on_user: "child.state.waitingOnUser",
  ready_for_review: "child.state.readyForReview",
  done: "child.state.done",
  failed: "child.state.failed",
  stopped: "child.state.stopped",
};

export const childStateKey = (state: ChildState): MessageId => STATE_KEY[state];

/**
 * What a session runs on, `default` where nothing says otherwise (#2811 FR-008): the model its CLI last
 * reported, else the one chosen for it, and its effort. With no session yet, what `stored` says it will start on.
 */
export function shownChoice(
  session: Session | undefined,
  stored: { model?: string | null; effort?: string | null } = {},
): { model: string; effort: string } {
  const on = session ? (session.kind === "structured" ? session : {}) : stored;
  return {
    model: (session?.kind === "structured" ? session.reportedModel : undefined) ?? on.model ?? "default",
    effort: on.effort ?? "default",
  };
}

/** A child's pull request as its chip reads: `<project label>/<repository> #<n>`. */
export function prLabel(
  projectLabel: string,
  repository: string,
  number: number,
): string {
  return `${projectLabel}/${repository} #${number}`;
}

/** Whether `question` waits for the user: pending and escalated, or its coordinator cannot answer (FR-032). */
export function waitsForUser(
  question: QuestionRow,
  coordinators: readonly CoordinatorView[] | undefined,
): boolean {
  if (question.status !== "pending") return false;
  if (question.escalated) return true;
  const c = coordinators?.find((x) => x.id === question.coordinator);
  // Only a running coordinator answers; starting, recovering, failed or removed ones leave it to the user.
  return c === undefined || c.runtime.state !== "running";
}

/** The questions under "Needs you", oldest first; of one coordinator when given (FR-032, US6). */
export function needsYouQuestions(
  snapshot: Pick<Snapshot, "questions" | "coordinators"> | null | undefined,
  coordinator?: string,
): QuestionRow[] {
  return (snapshot?.questions ?? [])
    .filter(
      (q) =>
        (coordinator === undefined || q.coordinator === coordinator) &&
        waitsForUser(q, snapshot?.coordinators),
    )
    .sort((a, b) => a.created_at - b.created_at);
}

/**
 * The questions to notify about (US9, FR-044): each waiting question once, never one already in
 * `seen`. The caller adds what it returns to `seen`.
 */
export function questionsToNotify(
  seen: ReadonlySet<string>,
  waiting: readonly QuestionRow[],
): QuestionRow[] {
  return waiting.filter((q) => !seen.has(q.request_id));
}

/** The coordinator's workers whose pod only the user can decide about: the ones no question stands for. */
export const usersWorkers = (children: readonly ChildRow[] | undefined, coordinator: string): ChildRow[] =>
  sortChildren(children ?? [], coordinator).filter((c) => isUsers(c.pod));

/** How much waits for the user, by coordinator id (the sidebar badge): questions, items overdue in review
 * (#2814 FR-046) and workers whose pod only the user can decide about (#3540). */
export function needsYouCounts(
  snapshot: Pick<Snapshot, "questions" | "coordinators" | "tasks" | "children"> | null | undefined,
): Map<string, number> {
  const out = new Map<string, number>();
  const workers = (snapshot?.children ?? []).filter((c) => isUsers(c.pod));
  for (const q of [...needsYouQuestions(snapshot), ...overdueItems(snapshot), ...workers])
    out.set(q.coordinator, (out.get(q.coordinator) ?? 0) + 1);
  return out;
}

/** A worker's state as a mark (R-COLOR-4), beside its word wherever workers are listed. */
export const childMark = (state: ChildState): { glyph: string; tone: StateTone } => MARK[state] ?? MARK.stopped;

/** Whether the worker rests without a pod because its `task` is on hold, whatever its session did last (#2968). */
export const restsOnHold = (c: ChildRow, task: TaskRow | undefined): boolean => task?.hold != null && c.state === "working" && c.pod?.without_pod != null && c.pod.without_pod.coming_back == null;

/** What a worker's row says of it in `state`, as its mark and its word. */
export const childShown = (c: ChildRow, task: TaskRow | undefined, state: ChildState = c.state): { glyph: string; tone: StateTone; word: MessageId } =>
  restsOnHold(c, task) ? { ...MARK.stopped, word: "child.state.onHold" } : { ...childMark(state), word: childStateKey(state) };

const MARK: Record<ChildState, { glyph: string; tone: StateTone }> = {
  working: { glyph: "●", tone: "success" },
  waiting_on_user: { glyph: "◆", tone: "attention" },
  ready_for_review: { glyph: "◆", tone: "attention" },
  done: { glyph: "✓", tone: "muted" },
  failed: { glyph: "✕", tone: "error" },
  stopped: { glyph: "■", tone: "muted" },
};
