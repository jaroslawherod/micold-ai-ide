// The mock's token use (#3141, contracts/client-api.md §1): one view with every part, two CI fix
// rounds, subagents and long names, and one view for each `nothing`. Its sums add up, as the
// orchestrator's do.
import type { CoordinatorLink, DoneRow, Figures, MarkState, Measures, Nothing, Period, SuggestionRow, TokenRule, TokenSubject as Subject, TokenUseView } from "../api";

export const MOCK_NOTHING: readonly Nothing[] = ["not_yet", "before_recording", "other_cli", "old_daemon", "none_in_period"];

/** The session id the mock answers with `nothing`, which its fixture does not list. */
export const mockNothingSession = (nothing: Nothing) => `use-${nothing}`;

const LONG_PATH = "apps/client/src/features/sessions/transcript/ToolCallBlock/RenderedOutputWithAVeryLongName.test.tsx";

function figures(total: number): Figures {
  const input = Math.floor(total * 0.04);
  const written = Math.floor(total * 0.11);
  const output = Math.floor(total * 0.05);
  const read = total - input - written - output;
  return { input, written, read, output, total, weighted: input + Math.floor(written * 1.25) + Math.floor(read / 10) + output * 5, split_estimated: 0 };
}

const sumOf = (totals: number[]) => totals.reduce((n, t) => n + t, 0);

const PARTS: [string, number | null, number, number][] = [
  ["implementation", null, 14, 940_000],
  ["ci_fixes", 1, 4, 310_000],
  ["plan", null, 3, 260_000],
  ["review_changes", null, 3, 180_000],
  ["ci_fixes", 2, 2, 150_000],
  ["ci", null, 2, 90_000],
  ["conflict_fixes", null, 1, 70_000],
  ["review_and_ship", null, 2, 60_000],
  ["other", null, 1, 40_000],
];

/** A coordinator's parts: what started the turn. */
const COORDINATOR_PARTS: [string, number | null, number, number][] = [
  ["user", null, 9, 620_000],
  ["worker_questions", null, 4, 210_000],
  ["worker_reports", null, 12, 480_000],
  ["returned_work", null, 3, 160_000],
  ["other_events", null, 5, 120_000],
  ["start", null, 2, 90_000],
];

/** A period shows less or more than the 30 days; a task and a session have none. */
const PERIOD_SCALE: Record<Period, number> = { d7: 0.25, d30: 1, d90: 2, all: 3 };

/** The removed coordinator, of which only the record is left. */
export const MOCK_REMOVED_COORDINATOR = "use-removed";

const itemOf = (part: string, thing: string, name: string, total: number, estimated = true) => ({ part, thing, name, figures: figures(total), estimated });

function sources(total: number, scale = 1): TokenUseView["sources"] {
  const item = (part: string, thing: string, name: string, tokens: number, estimated = true) => itemOf(part, thing, name, Math.floor(tokens * scale), estimated);
  const named = {
    micold: [item("role_prompt", "other", "", 40_000), item("tool", "tool", "mcp__micold__report_pr_with_a_very_long_tool_name_for_wrapping", 90_000), item("flow_instructions", "other", "", 30_000), item("skill", "skill", "speckit-autopilot", 50_000)],
    harness: [item("instructions", "file", "CLAUDE.md", 110_000), item("skill", "skill", "ui-design", 30_000), item("agent", "agent", "autopilot-unit", 20_000), item("mcp_server", "server", "claude-docs", 15_000)],
    claude_code: [item("own_instructions", "other", "", 320_000), item("tool", "tool", "Bash", 90_000), item("user_configuration", "file", "~/.claude/CLAUDE.md", 25_000)],
  };
  const rows = Object.entries(named).map(([source, items]) => ({ source, figures: figures(sumOf(items.map((i) => i.figures.total))), items }));
  const rest = total - sumOf(rows.map((r) => r.figures.total));
  const messages = Math.floor(rest / 4);
  rows.push({ source: "conversation", figures: figures(rest), items: [itemOf("tool_outputs", "other", "", rest - messages, false), itemOf("messages", "other", "", messages, false)] });
  return rows.sort((a, b) => b.figures.total - a.figures.total);
}

const tool = (name: string, calls: number, failed: number, added: number, carried: number) => ({ tool: name, calls, failed, added, carried, sum: added + carried });

const entry = (session: string, toolName: string, label: string, tokens: number, requests: number, reads: number) => ({
  session,
  tool: toolName,
  label,
  at: Date.UTC(2026, 11, 28, 10, 0),
  tokens,
  requests,
  carried: tokens * requests,
  weighted: Math.floor((tokens * requests) / 10) + tokens,
  reads,
});

const empty = (subject: Subject, name: string | null): TokenUseView => ({
  subject,
  name,
  removed: false,
  incomplete: [],
  at_least: false,
  total: figures(0),
  subagents: figures(0),
  parts: [],
  sources: [],
  micold_tool_outputs: 0,
  tools: [],
  outputs: [],
  reads: [],
  more_outputs: false,
  more_reads: false,
  measures: {
    startup: [],
    peak: null,
    rebuilds: [],
    rebuild_causes: [],
    compactions: [],
    agents: [],
    failed: [],
    ci_rounds: [],
    causes_at_least: false,
    more_rebuilds: false,
    more_compactions: false,
    more_agents: false,
  },
  rows: [],
  rows_left: 0,
  suggestions: [],
  done: [],
  not_useful: [],
  coordinators: [],
});

/** What the mock answers for a thing that has nothing to show. */
export function mockNothingView(subject: Subject, nothing: Nothing): TokenUseView {
  return { ...empty(subject, subject.kind === "session" ? "session with no figures" : "task with no figures"), nothing };
}

const partRows = (parts: typeof PARTS, scale: number): TokenUseView["parts"] =>
  parts.map(([part, round, turns, all]) => {
    const total = Math.floor(all * scale);
    return {
      part,
      round,
      turns,
      figures: figures(total),
      models: [
        { model: "claude-opus-5-6", effort: "high", figures: figures(total - Math.floor(total / 5)) },
        { model: "claude-haiku-5-5", effort: null, figures: figures(Math.floor(total / 5)) },
      ],
    };
  });

const startup = (source: string, part: string, thing: string, name: string, tokens: number, not_used = false) => ({ source, part, thing, name, tokens, not_used });

/** The measurements of a view: a session is `session`; the CI fix rounds are a task's and a project's. */
function measures(session: string, rounds: boolean): Measures {
  const at = Date.UTC(2026, 11, 28, 11, 0);
  return {
    startup: [
      startup("claude_code", "own_instructions", "other", "", 16_000),
      startup("harness", "instructions", "file", "CLAUDE.md", 9_000),
      startup("micold", "tool", "tool", "mcp__micold__report_pr_with_a_very_long_tool_name_for_wrapping", 2_400, true),
      startup("harness", "mcp_server", "server", "claude-docs", 1_800, true),
      startup("harness", "skill", "skill", "ui-design", 700),
      startup("harness", "agent", "agent", "autopilot-unit", 300, true),
    ],
    peak: { tokens: 148_000, at },
    rebuilds: [
      { session, at, tokens: 92_000, cause: "pause", owner: "harness" },
      { session, at: at + 3_600_000, tokens: 40_000, cause: "compaction", owner: "micold" },
    ],
    rebuild_causes: [
      { cause: "pause", count: 1, tokens: 92_000 },
      { cause: "compaction", count: 1, tokens: 40_000 },
    ],
    compactions: [{ session, at: at + 3_600_000, before: 148_000, after: 31_000, trigger: "auto" }],
    agents: [{ session, at, agent_type: "Explore", model: "claude-haiku-5-5", total: 210_000, returned: 1_900 }],
    failed: [{ tool: "Bash", failed: 6, tokens: 21_000 }],
    ci_rounds: rounds ? [{ round: 1, figures: figures(310_000) }, { round: 2, figures: figures(150_000) }] : [],
    causes_at_least: false,
    more_rebuilds: false,
    more_compactions: false,
    more_agents: false,
  };
}

/** What all full views share: the parts, sources and tool outputs, and the lines that say what is lost. */
function full(subject: Subject, name: string | null, parts: typeof PARTS, scale: number, session: string, rounds: boolean): TokenUseView {
  const rows = partRows(parts, scale);
  const total = sumOf(rows.map((r) => r.figures.total));
  return {
    ...empty(subject, name),
    at_least: true,
    total: figures(total),
    subagents: figures(Math.floor(total / 5)),
    parts: rows,
    sources: sources(total, scale),
    micold_tool_outputs: 34_000,
    tools: [tool("Read", 61, 0, 180_000, 640_000), tool("Bash", 48, 6, 90_000, 310_000), tool("Grep", 20, 0, 25_000, 60_000)],
    outputs: [entry(session, "Bash", "cargo test -p micold-core token_use -- --nocapture --test-threads=1 and more arguments", 24_000, 18, 1), entry(session, "Read", LONG_PATH, 12_000, 30, 1)],
    reads: [entry(session, "Read", LONG_PATH, 12_000, 30, 4)],
    more_outputs: true,
    measures: measures(session, rounds),
  };
}

const at = (hour: number) => Date.UTC(2026, 11, 28, hour, 0);

const day = (date: number) => Math.floor(date / 86_400_000);

export const MOCK_RULES: readonly TokenRule[] = ["oversized_output", "read_again", "never_used", "cache_rebuilt", "subagent_return", "ci_fixes"];

const suggested = (rule: TokenRule, key: string, owner: SuggestionRow["owner"], tokens: number, weighted: number, cases: number, tasks: number, session: string | null, label = "", task: string | null = null): SuggestionRow => ({
  rule,
  key,
  owner,
  cases,
  tasks,
  sessions: Math.max(tasks, 1),
  tokens,
  weighted,
  evidence: session === null ? null : { session, task, label, at: at(10) },
});

/** A project's open suggestions, every rule, the largest first; a task and a session have the first two. */
const projectSuggestions = (session: string): SuggestionRow[] => [
  suggested("oversized_output", "cargo test", "project", 2_100_000, 310_000, 9, 7, session, "cargo test -p micold-core token_use -- --nocapture"),
  suggested("read_again", LONG_PATH, "project", 480_000, 71_000, 12, 4, session, LONG_PATH),
  suggested("ci_fixes", "ci_fixes", "project", 460_000, 66_000, 3, 2, "use-worker-2", MOCK_ROWS["use-task-1"]!, "use-task-1"),
  suggested("never_used", "server:claude-docs", "project", 168_000, 26_000, 40, 8, null),
  suggested("cache_rebuilt", "pause", "micold", 0, 21_000, 5, 3, session, ""),
  suggested("subagent_return", "Explore", "project", 120_000, 18_000, 6, 3, session, "Explore"),
  suggested("never_used", "tool:mcp__micold__report_pr_with_a_very_long_tool_name_for_wrapping", "micold", 90_000, 14_000, 38, 8, null),
];

const coordinatorSuggestions = (session: string): SuggestionRow[] => [
  suggested("oversized_output", "mcp__micold__list_queue", "micold", 900_000, 130_000, 14, 0, session, "list_queue"),
  suggested("read_again", "notes/plan.md", "coordinator", 300_000, 45_000, 9, 0, session, "notes/plan.md"),
  suggested("cache_rebuilt", "pause", "micold", 0, 30_000, 4, 0, session),
  suggested("never_used", "agent:autopilot-reviewer", "coordinator", 80_000, 12_000, 30, 0, null),
  suggested("subagent_return", "general-purpose", "coordinator", 60_000, 9_000, 3, 0, session, "general-purpose"),
];

const side = (n: number, saving: number, total: number, weighted: number) => ({ n, saving, total, weighted });

/** A project's done and not useful: one compared per task, one short of tasks, one set aside. */
function projectMarks(session: string): Pick<TokenUseView, "done" | "not_useful"> {
  const grep = suggested("oversized_output", "grep", "project", 90_000, 13_000, 2, 1, session, "grep -rn token apps packages");
  return {
    done: [
      {
        rule: "oversized_output",
        key: "grep",
        done_on: day(Date.UTC(2026, 11, 20)),
        still_occurs: true,
        compare: { before: side(12, 40_000, 1_200_000, 300_000), after: side(5, 0, 900_000, 220_000), missing_before: 0, missing_after: 0, left_out: 1 },
        suggestion: grep,
      },
      { rule: "read_again", key: "README.md", done_on: day(Date.UTC(2026, 11, 27)), still_occurs: false, compare: { before: null, after: null, missing_before: 0, missing_after: 2, left_out: 0 }, suggestion: null },
    ],
    not_useful: [suggested("never_used", "server:old-server", "project", 0, 0, 0, 0, null)],
  };
}

/** A coordinator's done one, compared per turn. */
const coordinatorMarks = (): Pick<TokenUseView, "done" | "not_useful"> => ({
  done: [{ rule: "oversized_output", key: "cat", done_on: day(Date.UTC(2026, 11, 22)), still_occurs: false, compare: { before: side(6, 9_000, 210_000, 52_000), after: side(4, 0, 160_000, 41_000), missing_before: 0, missing_after: 0, left_out: 0 }, suggestion: null }],
  not_useful: [],
});

/** What the user marked, by rule and key. */
export type MockMarks = Map<string, { rule: TokenRule; key: string; state: MarkState }>;

export const markKey = (rule: string, key: string) => `${rule} ${key}`;

/** `view` with the marks set since: each takes its suggestion out of every list and into the one of its state. */
export function applyMarks(view: TokenUseView, marks: MockMarks | undefined): TokenUseView {
  if (!marks) return view;
  let { suggestions, done, not_useful } = view;
  for (const [id, { rule, key, state }] of marks) {
    const other = (r: { rule: string; key: string }) => markKey(r.rule, r.key) !== id;
    const row = suggestions.find((r) => !other(r)) ?? not_useful.find((r) => !other(r)) ?? done.find((r) => !other(r))?.suggestion ?? null;
    const zero = suggested(rule, key, "project", 0, 0, 0, 0, null);
    suggestions = suggestions.filter(other);
    done = done.filter(other);
    not_useful = not_useful.filter(other);
    if (state === "not_useful") not_useful = [...not_useful, row ?? zero];
    else if (state === "open") suggestions = row && row.cases > 0 ? [...suggestions, row].sort((a, b) => b.weighted - a.weighted) : suggestions;
    else done = [...done, { rule, key, done_on: state.done, still_occurs: false, compare: { before: null, after: null, missing_before: 0, missing_after: 3, left_out: 0 }, suggestion: row } satisfies DoneRow];
  }
  return { ...view, suggestions, done, not_useful };
}

/** `total` in shares, the last one taking what is left, so that the rows add up to it. */
function split(total: number, shares: number[]): number[] {
  const all = sumOf(shares);
  const parts = shares.map((s) => Math.floor((total * s) / all));
  parts[parts.length - 1] = total - sumOf(parts.slice(0, -1));
  return parts;
}

const rowOf = (kind: "task" | "session", id: string, name: string | null, hour: number, total: number, parts: [string, number][]): TokenUseView["rows"][number] => ({
  kind,
  id,
  name,
  started: at(hour),
  figures: figures(total),
  parts: parts.map(([part, share]) => ({ part, round: null, figures: figures(Math.floor(total * share)) })),
});

/** The mock's full view of a task or a session, named as the orchestrator names it. */
export function mockTokenUse(subject: Subject, name: string | null, coordinators: CoordinatorLink[] = []): TokenUseView {
  const total = sumOf(PARTS.map((p) => p[3]));
  const session = subject.kind === "session" ? subject.id : "use-worker-1";
  const view = full(subject, name, PARTS, 1, session, subject.kind === "task");
  const rows: TokenUseView["rows"] =
    subject.kind === "task"
      ? [
          { kind: "session", id: "use-worker-1", name: "Worker: issue 3141, token use dashboard, first implementation session", started: at(9), figures: figures(total - 450_000), parts: [{ part: "implementation", round: null, figures: figures(total - 450_000) }] },
          { kind: "session", id: "use-worker-2", name: null, started: at(14), figures: figures(450_000), parts: [{ part: "ci_fixes", round: 2, figures: figures(450_000) }] },
        ]
      : [];
  return { ...view, subagents: figures(420_000), rows, suggestions: projectSuggestions(session).slice(0, 2), coordinators: subject.kind === "task" ? coordinators : [] };
}

/** What the rows of the mock's project and coordinator name, so that a row opens a page. */
export const MOCK_ROWS: Readonly<Record<string, string>> = {
  "use-task-1": "Fix the login",
  "use-task-2": "Token use dashboard",
  "use-task-3": "Remove the old settings page",
  "use-loose-1": "Session without a task in the app",
  "use-coordinator-1": "Coordinator: first session",
  "use-coordinator-2": "Coordinator: after the compaction",
};

/** A project: its tasks and one session without a task, and its coordinators' tokens beside. */
export function mockProjectTokenUse(subject: Subject, name: string, period: Period, coordinators: CoordinatorLink[]): TokenUseView {
  const view = full(subject, name, PARTS, PERIOD_SCALE[period], "use-worker-1", true);
  const [login, dashboard, cleanup, loose] = split(view.total.total, [40, 30, 20, 10]) as [number, number, number, number];
  return {
    ...view,
    rows: [
      rowOf("task", "use-task-1", MOCK_ROWS["use-task-1"]!, 9, login, [["plan", 0.2], ["implementation", 0.6], ["ci_fixes", 0.2]]),
      rowOf("task", "use-task-2", MOCK_ROWS["use-task-2"]!, 11, dashboard, [["plan", 0.3], ["implementation", 0.7]]),
      rowOf("task", "use-task-3", MOCK_ROWS["use-task-3"]!, 13, cleanup, [["implementation", 0.8], ["ci", 0.2]]),
      rowOf("session", "use-loose-1", null, 15, loose, []),
    ],
    beside: figures(Math.floor(view.total.total / 4)),
    coordinators,
    suggestions: projectSuggestions("use-worker-1"),
    ...projectMarks("use-worker-1"),
  };
}

/** A coordinator, a removed one without a name: its sessions, and the tasks it handed out beside them. */
export function mockCoordinatorTokenUse(subject: Subject, name: string | null, period: Period): TokenUseView {
  const view = full(subject, name, COORDINATOR_PARTS, PERIOD_SCALE[period], "use-coordinator-1", false);
  const [first, second] = split(view.total.total, [60, 40]) as [number, number];
  const beside = Math.floor(view.total.total * 6);
  const [login, dashboard] = split(beside, [55, 45]) as [number, number];
  return {
    ...view,
    removed: subject.id === MOCK_REMOVED_COORDINATOR,
    rows: [
      rowOf("session", "use-coordinator-1", MOCK_ROWS["use-coordinator-1"]!, 8, first, [["user", 0.5], ["worker_reports", 0.5]]),
      rowOf("session", "use-coordinator-2", MOCK_ROWS["use-coordinator-2"]!, 16, second, [["user", 0.3], ["worker_questions", 0.7]]),
      rowOf("task", "use-task-1", MOCK_ROWS["use-task-1"]!, 9, login, [["plan", 0.2], ["implementation", 0.8]]),
      rowOf("task", "use-task-2", MOCK_ROWS["use-task-2"]!, 11, dashboard, [["implementation", 1]]),
    ],
    beside: figures(beside),
    suggestions: coordinatorSuggestions("use-coordinator-1"),
    ...coordinatorMarks(),
  };
}
