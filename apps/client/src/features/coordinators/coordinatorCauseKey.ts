// A coordinator's runtime in words (#2778, FR-006, FR-007, data-model.md *Cause strings*): the
// server sends a daemon-free cause; the client maps it, and the state, to catalog keys. No text
// here can name a daemon or a pod.
import type { CoordinatorCause, CoordinatorRuntime } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";

const CAUSES: Readonly<Record<CoordinatorCause, MessageId>> = {
  start_failed: "coordinator.cause.startFailed",
  lost: "coordinator.cause.lost",
  waiting: "coordinator.cause.waiting",
  owned: "coordinator.cause.owned",
  session_ended: "coordinator.cause.sessionEnded",
  unavailable: "coordinator.cause.unavailable",
  unknown: "coordinator.cause.unknown",
};

/** Every cause the server sends, for the tests. */
export const COORDINATOR_CAUSES = Object.keys(CAUSES) as CoordinatorCause[];

/** The catalog key of a cause; one this build does not know reads as unknown. */
export function coordinatorCauseKey(cause: string): MessageId {
  return Object.hasOwn(CAUSES, cause) ? CAUSES[cause as CoordinatorCause] : "coordinator.cause.unknown";
}

const STATES: Readonly<Record<string, MessageId>> = {
  not_started: "coordinator.state.notStarted",
  starting: "coordinator.state.starting",
  running: "coordinator.state.running",
  recovering: "coordinator.state.recovering",
  removing: "coordinator.state.removing",
  failed: "coordinator.state.failed",
  removed: "coordinator.state.removed",
};

/** The catalog key of a runtime state. */
export function coordinatorStateKey(state: string): MessageId {
  return Object.hasOwn(STATES, state) ? STATES[state]! : "coordinator.state.unknown";
}

/** What the coordinator's chat offers in a runtime state (FR-006, US2 s2). */
export interface ComposerState {
  /** The composer takes a goal. */
  enabled: boolean;
  /** Why it does not, in words: the state, and the cause when there is one. */
  reason?: { id: MessageId; state: MessageId; cause?: MessageId };
  /** "Start again" is offered (a `failed` coordinator, the built `StartCoordinator`). */
  startAgain: boolean;
  /** "Start" is offered (never started yet). */
  start: boolean;
}

export function composerState(runtime: CoordinatorRuntime): ComposerState {
  const state = coordinatorStateKey(runtime.state);
  if (runtime.state === "running" && runtime.session) return { enabled: true, startAgain: false, start: false };
  const cause = runtime.cause ? coordinatorCauseKey(runtime.cause) : undefined;
  return {
    enabled: false,
    reason: cause ? { id: "coordinator.composer.disabledCause", state, cause } : { id: "coordinator.composer.disabled", state },
    startAgain: runtime.state === "failed",
    start: runtime.state === "not_started",
  };
}
