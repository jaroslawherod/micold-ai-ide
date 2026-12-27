// Picking a GitHub issue for a new worktree (#2061 M4c2, US2 scenario 2): the project's open issues,
// read by the daemon with its own `gh` login.
import type { IssueRow, OrchestratorApi, Project } from "@micold/protocol";
import type { useT } from "../../i18n/IntlProvider";
import { errorKeyOf } from "../../platform/api/errors";
import { SHOWN, type ListingSource } from "../workspaces/ListingPicker";

export { SEARCH_PAUSE_MS } from "../workspaces/ListingPicker";

export function matchIssues(rows: readonly IssueRow[], query: string): IssueRow[] {
  const q = query.trim().toLowerCase();
  const number = q.replace(/^#/, "");
  return rows.filter((i) => !q || i.title.toLowerCase().includes(q) || (number !== "" && String(i.number).startsWith(number))).slice(0, SHOWN);
}

export function issueSource(t: ReturnType<typeof useT>, orchestrator: OrchestratorApi, project: Project): ListingSource<IssueRow> {
  return {
    list: (search) => orchestrator.listIssues(project.daemonId, project.id, search).then((l) => ({ rows: l.issues, complete: l.complete })),
    match: matchIssues,
    errorKey: errorKeyOf,
    keyOf: (i) => String(i.number),
    label: (i) => t("worktree.new.issueOption", { number: i.number, title: i.title }),
    testID: "worktree-issue-search",
    messages: { search: "worktree.new.issueSearch", loading: "worktree.new.issuesLoading", none: "worktree.new.noIssue" },
  };
}
