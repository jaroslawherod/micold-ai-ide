// A project's worktree review status (#2061 M4c2, US2 scenario 3): pull request, checks and issue
// state, read by the daemon with its own `gh` login. Read when the project's worktrees change and
// again every few minutes while it is shown. Each read runs `gh` on the daemon's machine and spends
// its GitHub rate limit, so a refusal that will not change by itself (no `gh`, no GitHub remote,
// GitHub off) and a reading with nothing to read stop the refresh until the worktrees change.
import { useEffect, useState } from "react";
import { ApiError, type Project, type ReviewReading } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";

/** How often a shown project's review status is read again. */
export const REVIEW_REFRESH_MS = 3 * 60_000;

/** Refusals a later read would only repeat. */
const LASTING = new Set(["github_disabled", "no_github_remote", "gh_missing"]);

/** `reading` is the last good one, kept through a passing failure so the badges do not flicker. */
export type ReviewState = { kind: "loading" } | { kind: "failed"; reason: MessageId; reading?: ReviewReading } | { kind: "ready"; reading: ReviewReading };

/** `locations` is a key of the project's worktrees, so a new or removed one reads again. */
/** `generation`: a change re-reads at once (the Changes view's Refresh, #2098). */
export function useReviewStatus(project: Project, locations: string, enabled: boolean, generation = 0): ReviewState {
  const { orchestrator } = useApi();
  const [state, setState] = useState<ReviewState>({ kind: "loading" });
  useEffect(() => {
    setState({ kind: "loading" });
    if (!enabled) return;
    let current = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let last: ReviewReading | undefined;
    const read = () =>
      orchestrator.reviewStatus(project.daemonId, project.id).then(
        (reading) => {
          if (!current) return;
          last = reading;
          setState({ kind: "ready", reading });
          if (reading.pullRequests || reading.issues) timer = setTimeout(read, REVIEW_REFRESH_MS);
        },
        (err: unknown) => {
          if (!current) return;
          setState({ kind: "failed", reason: errorKeyOf(err), reading: last });
          const lasting = err instanceof ApiError && err.reason !== undefined && LASTING.has(err.reason);
          if (!lasting) timer = setTimeout(read, REVIEW_REFRESH_MS);
        },
      );
    void read();
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [orchestrator, project, locations, enabled, generation]);
  return state;
}
