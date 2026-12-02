// A project's worktree review status (#2061 M4c2, US2 scenario 3): pull request, checks and issue
// state, read by the daemon with its own `gh` login. Read when the project's worktrees change and
// again every minute while it is shown; a failure is kept as a translated reason.
import { useEffect, useState } from "react";
import type { Project, ReviewReading } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";

/** How often a shown project's review status is read again. */
export const REVIEW_REFRESH_MS = 60_000;

export type ReviewState = { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; reading: ReviewReading };

/** `locations` is a key of the project's worktrees, so a new or removed one reads again. */
export function useReviewStatus(project: Project, locations: string, enabled: boolean): ReviewState {
  const { orchestrator } = useApi();
  const [state, setState] = useState<ReviewState>({ kind: "loading" });
  useEffect(() => {
    if (!enabled) return;
    let current = true;
    const read = () =>
      orchestrator.reviewStatus(project.daemonId, project.id).then(
        (reading) => current && setState({ kind: "ready", reading }),
        (err: unknown) => current && setState({ kind: "failed", reason: errorKeyOf(err) }),
      );
    void read();
    const timer = setInterval(read, REVIEW_REFRESH_MS);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [orchestrator, project, locations, enabled]);
  return state;
}
