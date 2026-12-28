// The restarts of dead workers that a board's cards ask for (#2904 US3), by task. Kept above the cards: one
// that changes its column, or a phone's column, is drawn anew while its restart is on the way.
import { useEffect } from "react";
import type { TaskRow } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useApi } from "../../platform/api/ApiProvider";
import { errorKeyOf } from "../../platform/api/errors";
import { useChangingState } from "../../platform/api/useMayChange";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { mayRestart } from "./board";

/** A restart on its way, or why the last one was refused. */
export interface WorkerRestart {
  failure?: MessageId;
}

const NONE: Readonly<Record<string, WorkerRestart>> = {};

export interface WorkerRestarts {
  of(task: string): WorkerRestart | undefined;
  restart(task: TaskRow): void;
}

export function useWorkerRestarts(): WorkerRestarts {
  const { orchestrator } = useApi();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const [restarts, setRestarts] = useChangingState(NONE);
  // A refusal is about the mark it was asked for: it goes with it.
  useEffect(() => {
    const kept = Object.entries(restarts).filter(([id, r]) => !r.failure || tasks?.some((t) => t.id === id && mayRestart(t)));
    if (kept.length < Object.keys(restarts).length) setRestarts(Object.fromEntries(kept));
  }, [restarts, tasks, setRestarts]);
  return {
    of: (task) => restarts[task],
    restart({ id, unit }) {
      if (unit == null) return;
      const mine: WorkerRestart = {};
      // An answer counts only for the restart it is of: a lost role or a later try has replaced the others.
      const answer = (next?: WorkerRestart) =>
        setRestarts((all) => {
          if (all[id] !== mine) return all;
          return next ? { ...all, [id]: next } : Object.fromEntries(Object.entries(all).filter(([task]) => task !== id));
        });
      setRestarts((all) => ({ ...all, [id]: mine }));
      orchestrator.startWorkerSession(unit).then(
        () => answer(),
        (err: unknown) => answer({ failure: errorKeyOf(err) }),
      );
    },
  };
}
