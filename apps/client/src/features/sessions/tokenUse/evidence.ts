// Where the largest case of a suggestion stands on the page (#3141, contracts/ui.md 4): the row of the
// list that names it, or the list where the row is not among those kept.
import type { SuggestionRow, TokenUseView } from "@micold/protocol";

export const evidenceRow = (list: string, at: number) => `token-use-${list}-row-${at}`;

/** The test id of what *Show the evidence* leads to; null for a suggestion without a case to show. */
export function evidenceTarget(view: TokenUseView, { rule, evidence }: SuggestionRow): string | null {
  if (!evidence) return null;
  const at = (list: string, found: number) => (found < 0 ? `token-use-${list}` : evidenceRow(list, found));
  const { session, label, task } = evidence;
  const entry = (e: { session: string; label: string }) => e.session === session && e.label === label;
  const turn = (e: { session: string; at: number }) => e.session === session && e.at === evidence.at;
  switch (rule) {
    case "oversized_output":
      return at("outputs", view.outputs.findIndex(entry));
    case "read_again":
      return at("reads", view.reads.findIndex(entry));
    case "subagent_return":
      return at("agents", view.measures.agents.findIndex(turn));
    case "cache_rebuilt":
      return at("rebuilds", view.measures.rebuilds.findIndex(turn));
    case "ci_fixes":
      return view.rows.some((r) => r.kind === "task" && r.id === task) ? `token-use-task-${task}` : "token-use-rounds";
    default:
      return null;
  }
}

type Page = { querySelector(selector: string): { scrollIntoView?(options: object): void } | null };

/** The DOM's own, which React Native's types do not name. */
export const showEvidence = (testID: string) => (globalThis as unknown as { document?: Page }).document?.querySelector(`[data-testid="${testID}"]`)?.scrollIntoView?.({ block: "center" });
