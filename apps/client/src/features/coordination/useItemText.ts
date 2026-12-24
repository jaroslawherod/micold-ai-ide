// What the board and "Needs you" say about an item in words (#2814 FR-044, FR-046, FR-047): what it waits
// for, who decided about it, and why a decision could not be carried out yet.
import type { PrRow, TaskRow } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { PHASE_KEY, WAIT_KEY } from "./board";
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
}

export function useItemText(): (task: TaskRow) => ItemText {
  const t = useT();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  return (task) => {
    const { waiting, decision } = task;
    const after = task.after ? (tasks?.find((x) => x.id === task.after)?.title ?? task.after) : "";
    const wait = !waiting
      ? null
      : waiting.cause === "github_unreadable"
        ? t(ciReasonKey(waiting.reason))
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
    return { wait, decision: decided, error };
  };
}
