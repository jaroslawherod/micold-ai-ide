// A worktree's runs (#1956, data-model *Run*, *WorktreeRuns*): its sessions split into those running in
// parallel (working, waiting) and the rest, derived from the snapshot with no state of its own. A
// session of an unreachable daemon is listed but unavailable and never counted as running.
import { assertNever, type LocationId, type Session, type SessionState, type Snapshot } from "@micold/protocol";
import { triageGroup, TRIAGE_ORDER } from "../../platform/overview/triage";
import { workersOf } from "../../sessions/attention/attention";

export interface Run {
  session: Session;
  /** Its daemon is not offline and the session is reachable (FR-006). */
  available: boolean;
  running: boolean;
  isError: boolean;
}

export interface WorktreeRuns {
  running: Run[];
  notRunning: Run[];
  /** Running runs that are available; the badge shows from `PARALLEL_MIN`. */
  parallelCount: number;
}

/** The count from which the badge appears. */
export const PARALLEL_MIN = 2;

/** Whether a state is one that runs in parallel: the one place that decides it. */
export function isRunning(state: SessionState): boolean {
  switch (state) {
    case "working":
    case "waiting":
      return true;
    case "idle":
    case "error":
    case "stopped":
      return false;
    default:
      return assertNever(state);
  }
}

/** The location's sessions in the two groups, each in Overview urgency order, then snapshot order. */
export function worktreeRuns(snapshot: Snapshot, location: LocationId): WorktreeRuns {
  const loc = snapshot.locations.find((l) => l.id === location);
  const project = loc && snapshot.projects.find((p) => p.id === loc.projectId);
  const offline = project ? snapshot.daemons.find((d) => d.id === project.daemonId)?.status === "offline" : false;
  const runs: Run[] = snapshot.sessions
    .filter((s) => s.locationId === location)
    .map((session) => ({
      session,
      available: !offline && session.reachable !== false,
      running: isRunning(session.state),
      isError: session.state === "error",
    }));
  // A stable sort keeps snapshot order within a rank.
  const workers = workersOf(snapshot.children);
  const rank = (s: Session) => TRIAGE_ORDER.indexOf(triageGroup(s, undefined, workers));
  runs.sort((a, b) => rank(a.session) - rank(b.session));
  const running = runs.filter((r) => r.running);
  return { running, notRunning: runs.filter((r) => !r.running), parallelCount: running.filter((r) => r.available).length };
}

/** How many sessions of the location run in parallel now (available ones only). */
export function parallelCount(snapshot: Snapshot, location: LocationId): number {
  return worktreeRuns(snapshot, location).parallelCount;
}
