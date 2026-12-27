// Sessions that need the user (2174 FR-002, data-model *Needs-you set*): waiting, or flagged by the
// daemon when one asked for the user while no window had it in view. A stopped session needs nobody, and
// a coordinator's worker only what it waits for the user with (3075). The one open here is in view, so it
// is left out. The status bar, the Overview, the attention list, the rows and notifications all use it.
import type { ChildRow, Session, SessionId, SessionState } from "@micold/protocol";

/** The sessions that are a coordinator's workers, each with its row. */
export type Workers = ReadonlyMap<SessionId, ChildRow>;
const NO_WORKERS: Workers = new Map();

/** The row of the worker that runs as `session`, the latest when a session had several. */
export function workerRow(children: readonly ChildRow[] | undefined, session: SessionId): ChildRow | undefined {
  return children?.findLast((c) => c.session === session);
}

export function workersOf(children: readonly ChildRow[] | undefined): Workers {
  return new Map((children ?? []).flatMap((c) => (c.session ? [[c.session as SessionId, c] as const] : [])));
}

/** The one rule. `mark` is what asks for a session that is not a worker. */
function asks(s: Session, worker: ChildRow | undefined, mark: boolean): boolean {
  if (!worker) return s.state !== "stopped" && mark;
  // An unreachable pod's worker is shown by the offline note and the coordinator desk, not counted.
  if (worker.pod?.state === "unreachable") return false;
  return worker.pod?.state === "kept" || (worker.state === "waiting_on_user" && s.state !== "stopped");
}

/** Whether a session needs the user, and is not the one open in view. */
export function needsYou(s: Session, open: SessionId | undefined, workers: Workers = NO_WORKERS): boolean {
  return s.id !== open && asks(s, workers.get(s.id), s.state === "waiting" || s.attention === true);
}

/** Whether a session's row carries the needs-you mark: only a flag, or what a worker waits for. */
export function marked(s: Session, worker: ChildRow | undefined): boolean {
  return asks(s, worker, s.attention === true);
}

/** The state a row shows: a worker that finished its turn and needs nothing is idle, not "Waiting for you". */
export function shownState(s: Session, worker: ChildRow | undefined): SessionState {
  if (!worker || s.state !== "waiting" || worker.state === "waiting_on_user") return s.state;
  return asks(s, worker, true) ? s.state : "idle";
}

/**
 * The sessions that newly need attention since `before` and are not in view: each gets one notification
 * (marked ones only). A worker whose question is in `announced` has that question's own notification.
 */
export function toNotify(before: ReadonlySet<SessionId>, sessions: readonly Session[], open: SessionId | undefined, hidden: boolean, workers: Workers = NO_WORKERS, announced: ReadonlySet<string> = new Set()): Session[] {
  return sessions.filter((s) => {
    const worker = workers.get(s.id);
    return marked(s, worker) && !announced.has(worker?.question ?? "") && !before.has(s.id) && (s.id !== open || hidden);
  });
}
