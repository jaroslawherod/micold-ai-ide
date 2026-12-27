// Picking a Jira ticket for a new worktree (#2061 M4c3b, US2 scenario 2): the project's open tickets,
// read by the daemon with its own Jira token file (D7); the web never sees the token.
import type { OrchestratorApi, Project, TicketRow } from "@micold/protocol";
import type { useT } from "../../i18n/IntlProvider";
import { jiraErrorKeyOf } from "../../platform/api/errors";
import { SHOWN, type ListingSource } from "../workspaces/ListingPicker";

/** Tickets whose summary or key holds `query`, ignoring case. */
export function matchTickets(rows: readonly TicketRow[], query: string): TicketRow[] {
  const q = query.trim().toLowerCase();
  return rows.filter((r) => !q || r.title.toLowerCase().includes(q) || r.key.toLowerCase().includes(q)).slice(0, SHOWN);
}

export function ticketSource(t: ReturnType<typeof useT>, orchestrator: OrchestratorApi, project: Project): ListingSource<TicketRow> {
  return {
    list: (search) => orchestrator.listTickets(project.daemonId, project.id, search).then((l) => ({ rows: l.tickets, complete: l.complete })),
    match: matchTickets,
    errorKey: jiraErrorKeyOf,
    keyOf: (r) => r.key,
    label: (r) => t("worktree.new.ticketOption", { key: r.key, title: r.title }),
    testID: "worktree-ticket-search",
    messages: { search: "worktree.new.ticketSearch", loading: "worktree.new.ticketsLoading", none: "worktree.new.noTicket" },
  };
}
