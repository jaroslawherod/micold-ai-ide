// The mock's token use (#3141, contracts/client-api.md §1): one view with every part, two CI fix
// rounds, subagents and long names, and one view for each `nothing`. Its sums add up, as the
// orchestrator's do.
import type { Figures, Nothing, TokenSubject as Subject, TokenUseView } from "../api";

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

const TOTAL = sumOf(PARTS.map((p) => p[3]));

const item = (part: string, thing: string, name: string, total: number, estimated = true) => ({ part, thing, name, figures: figures(total), estimated });

function sources(): TokenUseView["sources"] {
  const named = {
    micold: [item("role_prompt", "other", "", 40_000), item("tool", "tool", "mcp__micold__report_pr_with_a_very_long_tool_name_for_wrapping", 90_000), item("flow_instructions", "other", "", 30_000), item("skill", "skill", "speckit-autopilot", 50_000)],
    harness: [item("instructions", "file", "CLAUDE.md", 110_000), item("skill", "skill", "ui-design", 30_000), item("agent", "agent", "autopilot-unit", 20_000), item("mcp_server", "server", "claude-docs", 15_000)],
    claude_code: [item("own_instructions", "other", "", 320_000), item("tool", "tool", "Bash", 90_000), item("user_configuration", "file", "~/.claude/CLAUDE.md", 25_000)],
  };
  const rows = Object.entries(named).map(([source, items]) => ({ source, figures: figures(sumOf(items.map((i) => i.figures.total))), items }));
  const rest = TOTAL - sumOf(rows.map((r) => r.figures.total));
  const messages = Math.floor(rest / 4);
  rows.push({ source: "conversation", figures: figures(rest), items: [item("tool_outputs", "other", "", rest - messages, false), item("messages", "other", "", messages, false)] });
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
    more_rebuilds: false,
    more_compactions: false,
    more_agents: false,
  },
  rows: [],
  rows_left: 0,
  coordinators: [],
});

/** What the mock answers for a thing that has nothing to show. */
export function mockNothingView(subject: Subject, nothing: Nothing): TokenUseView {
  return { ...empty(subject, subject.kind === "session" ? "session with no figures" : "task with no figures"), nothing };
}

/** The mock's full view of `subject`, named as the orchestrator names it. */
export function mockTokenUse(subject: Subject, name: string | null): TokenUseView {
  const parts = PARTS.map(([part, round, turns, total]) => ({
    part,
    round,
    turns,
    figures: figures(total),
    models: [
      { model: "claude-opus-5-6", effort: "high", figures: figures(total - Math.floor(total / 5)) },
      { model: "claude-haiku-5-5", effort: null, figures: figures(Math.floor(total / 5)) },
    ],
  }));
  const session = subject.kind === "session" ? subject.id : "use-worker-1";
  const rows: TokenUseView["rows"] =
    subject.kind === "task"
      ? [
          { kind: "session", id: "use-worker-1", name: "Worker: issue 3141, token use dashboard, first implementation session", started: Date.UTC(2026, 11, 28, 9, 0), figures: figures(TOTAL - 450_000), parts: [{ part: "implementation", round: null, figures: figures(TOTAL - 450_000) }] },
          { kind: "session", id: "use-worker-2", name: null, started: Date.UTC(2026, 11, 28, 14, 0), figures: figures(450_000), parts: [{ part: "ci_fixes", round: 2, figures: figures(450_000) }] },
        ]
      : [];
  return {
    ...empty(subject, name),
    at_least: true,
    total: figures(TOTAL),
    subagents: figures(420_000),
    parts,
    sources: sources(),
    micold_tool_outputs: 34_000,
    tools: [tool("Read", 61, 0, 180_000, 640_000), tool("Bash", 48, 6, 90_000, 310_000), tool("Grep", 20, 0, 25_000, 60_000)],
    outputs: [entry(session, "Bash", "cargo test -p micold-core token_use -- --nocapture --test-threads=1 and more arguments", 24_000, 18, 1), entry(session, "Read", LONG_PATH, 12_000, 30, 1)],
    reads: [entry(session, "Read", LONG_PATH, 12_000, 30, 4)],
    more_outputs: true,
    rows,
  };
}
