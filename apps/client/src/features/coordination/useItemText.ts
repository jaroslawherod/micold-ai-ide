// What the board and "Needs you" say about an item in words (#2814 FR-044, FR-046, FR-047): what it waits
// for, who decided about it, and why a decision could not be carried out yet.
import type { FullRoom, PrRow, Taker, TaskRow } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { LACKS_KEY, OUTSIDE_KEY, PHASE_KEY, WAIT_KEY } from "./board";
import { projectLabel } from "./coordinatorCauseKey";
import { ciReasonKey } from "./PrChip";

type DecisionKind = NonNullable<TaskRow["decision"]>["kind"];

const DECISION_KEY: Record<Exclude<DecisionKind, "auto">, MessageId> = {
  approve: "board.decision.approve",
  changes: "board.decision.changes",
  reject_close: "board.decision.reject",
  reject_todo: "board.decision.reject",
};

/** The reason codes of a request that GitHub did not carry out; any other text is GitHub's own. */
const ERROR_KEY: Record<NonNullable<PrRow["ci_reason"]>, MessageId> = {
  no_token: "board.error.noToken",
  no_access: "board.error.noAccess",
  token_refused: "board.error.tokenRefused",
  rate_limited: "board.error.rateLimited",
  unavailable: "board.error.unavailable",
};

export interface ItemText {
  wait: string | null;
  decision: string | null;
  error: string | null;
  /** Who put it on hold, and for which task (#2956). */
  hold: string | null;
  /** Its place among the tasks that run first. */
  first: string | null;
  /** What it lacks to go on, or to start, as a first task. */
  lacks: string | null;
  /** The tasks that have the room it lacks. */
  holders: { task: string; text: string }[];
}

/** The words for room and for who has it (#2956 FR-018, FR-019). */
export function useRoomText(): { full(room: FullRoom): string; taker(taker: Taker): string; time(at: number): string } {
  const t = useT();
  const { formatDateTime } = useTranslator();
  const snapshot = useSnapshot((s) => s.snapshot);
  const kind = ({ room }: FullRoom) =>
    room.kind === "phase"
      ? t("board.first.room.phase", { phase: t(PHASE_KEY[room.phase]), project: projectLabel(room.project, snapshot?.projects) })
      : t(room.kind === "all_projects" ? "board.first.room.allProjects" : room.kind === "machine" ? "board.first.room.machine" : "board.first.room.pods");
  return {
    full: (full) => {
      const places = full.limit == null ? kind(full) : t("board.first.room.of", { room: kind(full), count: full.count, limit: full.limit });
      const outside = (full.outside ?? []).map((o) => t(OUTSIDE_KEY[o]));
      return outside.length > 0 ? t("board.first.room.outside", { room: places, others: outside.join(", ") }) : places;
    },
    taker: (taker) => {
      const crew = snapshot?.coordinators?.find((c) => c.id === taker.coordinator)?.name ?? t("board.unknownCoordinator");
      const state = taker.needs_person ? "board.first.taker.needsPerson" : taker.busy ? "board.first.taker.busy" : null;
      return [t(PHASE_KEY[taker.phase]), projectLabel(taker.project, snapshot?.projects), crew, ...(state ? [t(state)] : []), ...(taker.first ? [t("board.first.taker.first")] : [])].join(" · ");
    },
    time: (at) => formatDateTime(new Date(at * 1000)),
  };
}

export function useItemText(): (task: TaskRow) => ItemText {
  const t = useT();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const room = useRoomText();
  const titleOf = (id: string) => tasks?.find((x) => x.id === id)?.title ?? id;
  return (task) => {
    const { waiting, decision } = task;
    const after = task.after ? titleOf(task.after) : "";
    // The position is one part of the same text (#2903 FR-005); without one the wait reads as before.
    const wait = !waiting
      ? null
      : waiting.cause === "github_unreadable"
        ? t(ciReasonKey(waiting.reason))
        : waiting.cause === "phase" && waiting.position != null
          ? t("board.wait.phasePosition", { phase: t(PHASE_KEY[waiting.phase]), position: waiting.position })
          : t(waiting.cause === "dependency" && !task.holds_slot ? "board.wait.pausedDependency" : WAIT_KEY[waiting.cause], {
            title: after,
            phase: waiting.cause === "phase" ? t(PHASE_KEY[waiting.phase]) : "",
          });
    // The runtime's own decision is worth a word once it merged; before that the board's header says it.
    const decided = !decision
      ? null
      : decision.kind === "auto"
        ? task.phase === "done"
          ? t("board.decision.auto")
          : null
        : t(DECISION_KEY[decision.kind], { name: decision.by ?? t("board.decision.somebody") });
    const reason = decision?.error;
    const error = !reason ? null : Object.hasOwn(ERROR_KEY, reason) ? t(ERROR_KEY[reason as keyof typeof ERROR_KEY]) : t("board.error.github", { reason });
    const by = !task.hold ? "" : task.hold.by.kind === "user" ? task.hold.by.name : t("board.hold.byCoordinator");
    const hold = !task.hold ? null : task.hold.for_task ? t("board.hold.onHoldFor", { name: by, title: titleOf(task.hold.for_task) }) : t("board.hold.onHold", { name: by });
    const first = !task.first ? null : task.first.place === 1 ? t("board.first.first") : t("board.first.place", { place: task.first.place });
    const lack = task.first?.lacks;
    const lacks = !lack
      ? null
      : lack.cause === "room"
        ? t("board.first.lacks.room", { rooms: lack.full.map(room.full).join("; ") })
        : lack.cause === "no_space"
          ? t("board.first.lacks.noSpace", { time: room.time(lack.next_try) })
          : t(lack.cause === "dependency" && lack.on_hold ? "board.first.lacks.heldDependency" : LACKS_KEY[lack.cause], { title: after });
    const holders = lack?.cause === "room" ? lack.takers.map((x) => ({ task: x.task, text: t("board.first.holder", { title: x.title, state: room.taker(x) }) })) : [];
    return { wait, decision: decided, error, hold, first, lacks, holders };
  };
}
