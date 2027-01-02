// What a structured session used so far (#2061 T059): the tokens of its finished turns summed, and the
// cost the agent last reported (the agent reports the session's running total).
import type { ContentEntry, TurnUsage } from "@micold/protocol";
import { spawnTree, type SpawnRun } from "./spawnTree";

export interface SessionUsage {
  inputTokens: number;
  outputTokens: number;
  /** In US dollars; absent until a turn reported one. */
  costUsd?: number;
}

/** The usage of `entries`, after `before` of the entries left out (#3522), or `null` when no turn
 * reported any. */
export function usageOf(entries: readonly ContentEntry[], before?: TurnUsage | null): SessionUsage | null {
  let found = false;
  let inputTokens = 0;
  let outputTokens = 0;
  let costUsd: number | undefined;
  for (const usage of [before, ...entries.map((e) => e.usage)]) {
    if (!usage) continue;
    found = true;
    inputTokens += usage.input_tokens ?? 0;
    outputTokens += usage.output_tokens ?? 0;
    if (usage.cost_usd != null) costUsd = usage.cost_usd;
  }
  if (!found) return null;
  return costUsd === undefined ? { inputTokens, outputTokens } : { inputTokens, outputTokens, costUsd };
}

/** What the agent did so far: the distinct tool calls (subagent starts included) and the subagent runs. */
export interface SessionActivity {
  toolCalls: number;
  subagents: number;
}

export function activityOf(entries: readonly ContentEntry[]): SessionActivity {
  const calls = new Set<string>();
  for (const e of entries) if (e.kind === "tool_call" && e.tool_use_id) calls.add(e.tool_use_id);
  const count = (runs: readonly SpawnRun[]): number => runs.reduce((n, r) => n + 1 + count(r.children), 0);
  return { toolCalls: calls.size, subagents: count(spawnTree(entries).roots) };
}
