// The spawn tree of a structured session (#2061 T268, plan.md *M6c3 design*, *Spawn tree*). Pure:
// each agent tool call (`Task`, `Agent`) is a run; a run's parent is the run its call came from
// (`parent_tool_use_id`, none: the main agent); it runs until a tool result names its call, a turn
// outcome (a status entry with usage) follows it, as when the agent was interrupted, or the session
// ended. A run's entries leave the main flow and show under its call. An entry is placed under a run
// only when that run's call came before it, so the tree has no cycles; any other entry stays in the
// main flow, so nothing is hidden.
import type { ContentEntry } from "@micold/protocol";

/** The tools that start a subagent. */
const AGENT_TOOLS = new Set(["Task", "Agent"]);

export interface SpawnRun {
  /** Its agent tool call's id. */
  id: string;
  /** `subagent_type` from the call's input; null when absent or unreadable. */
  agentType: string | null;
  /** `description` from the call's input; null when absent or unreadable. */
  description: string | null;
  /** No tool result names its call yet, no turn ended after it, and the session goes on. */
  running: boolean;
  children: SpawnRun[];
}

export interface SpawnTree {
  /** The runs the main agent started, in order, each with its nested runs. */
  roots: SpawnRun[];
  /** The entries outside any held run, in order. */
  main: ContentEntry[];
  /** A run's own entries, in order (its nested runs' entries are under those runs). */
  entriesOf(id: string): ContentEntry[];
  /** Whether `call` starts a run: the first entry of an agent tool call's id. */
  isRun(call: ContentEntry): boolean;
}

/** The text of a tool call entry is `<name> <input JSON>`. */
function agentCall(entry: ContentEntry): { agentType: string | null; description: string | null } | null {
  if (entry.kind !== "tool_call" || !entry.tool_use_id) return null;
  const space = entry.text.indexOf(" ");
  const name = space < 0 ? entry.text : entry.text.slice(0, space);
  if (!AGENT_TOOLS.has(name)) return null;
  let input: unknown = null;
  try {
    input = JSON.parse(entry.text.slice(space + 1));
  } catch {
    // A cut input: the run is still shown, untyped.
  }
  const field = (key: string): string | null => {
    const v = input && typeof input === "object" ? (input as Record<string, unknown>)[key] : undefined;
    return typeof v === "string" && v !== "" ? v : null;
  };
  return { agentType: field("subagent_type"), description: field("description") };
}

/** `ended`: the session has ended, so no run goes on. */
export function spawnTree(entries: readonly ContentEntry[], ended = false): SpawnTree {
  const runs = new Map<string, SpawnRun>();
  const parents = new Map<string, string | null>();
  /** The `seq` of each run's call. */
  const starts = new Map<string, number>();
  const answered = new Set<string>();
  let lastOutcome = 0;
  /** The run `e` belongs to: its parent, when that is a run whose call came before it. */
  const runOf = (e: ContentEntry): string | null => {
    const parent = e.parent_tool_use_id;
    const start = parent ? starts.get(parent) : undefined;
    return parent && start !== undefined && start < e.seq ? parent : null;
  };
  for (const e of entries) {
    if (e.kind === "tool_result" && e.tool_use_id) answered.add(e.tool_use_id);
    // An unreadable line is a status entry too, but carries no usage: it ends no turn.
    if (e.kind === "status" && e.usage) lastOutcome = Math.max(lastOutcome, e.seq);
    const found = agentCall(e);
    if (found && e.tool_use_id && !runs.has(e.tool_use_id)) {
      runs.set(e.tool_use_id, { id: e.tool_use_id, ...found, running: true, children: [] });
      starts.set(e.tool_use_id, e.seq);
      parents.set(e.tool_use_id, runOf(e));
    }
  }
  const roots: SpawnRun[] = [];
  for (const [id, run] of runs) {
    run.running = !ended && !answered.has(id) && lastOutcome < starts.get(id)!;
    const parent = parents.get(id);
    const holder = parent ? runs.get(parent) : undefined;
    (holder ? holder.children : roots).push(run);
  }
  const main: ContentEntry[] = [];
  const byRun = new Map<string, ContentEntry[]>();
  for (const e of entries) {
    const parent = runOf(e);
    if (parent) {
      const held = byRun.get(parent);
      if (held) held.push(e);
      else byRun.set(parent, [e]);
    } else main.push(e);
  }
  return {
    roots,
    main,
    entriesOf: (id) => byRun.get(id) ?? [],
    isRun: (call) => call.kind === "tool_call" && !!call.tool_use_id && starts.get(call.tool_use_id) === call.seq,
  };
}
