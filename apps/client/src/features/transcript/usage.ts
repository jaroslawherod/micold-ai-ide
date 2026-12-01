// What a structured session used so far (#2061 T059): the tokens of its finished turns summed, and the
// cost the agent last reported (the agent reports the session's running total).
import type { ContentEntry } from "@micold/protocol";

export interface SessionUsage {
  inputTokens: number;
  outputTokens: number;
  /** In US dollars; absent until a turn reported one. */
  costUsd?: number;
}

/** The usage of `entries`, or `null` when no turn reported any. */
export function usageOf(entries: readonly ContentEntry[]): SessionUsage | null {
  let found = false;
  let inputTokens = 0;
  let outputTokens = 0;
  let costUsd: number | undefined;
  for (const { usage } of entries) {
    if (!usage) continue;
    found = true;
    inputTokens += usage.input_tokens ?? 0;
    outputTokens += usage.output_tokens ?? 0;
    if (usage.cost_usd != null) costUsd = usage.cost_usd;
  }
  if (!found) return null;
  return costUsd === undefined ? { inputTokens, outputTokens } : { inputTokens, outputTokens, costUsd };
}
