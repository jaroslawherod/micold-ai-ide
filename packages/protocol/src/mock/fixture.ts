// The mock's fixture (SC-001 data): 2 daemons, 6 projects, 30 worktrees, 64 sessions (one worktree holds six).
import type { ChangeList, ChangedFile, DiffLine, FileDiff, PrChangeList } from "../api";
import type { ContentEntry, SessionCommand } from "../generated/client-api";
import { daemonId, locationId, projectId, sessionId, type LocationId, type Snapshot, type SessionState } from "../types";

const STATES: SessionState[] = ["working", "waiting", "idle", "error", "stopped"];

/** Worktree `l`'s parent (#2174, FR-022): 3 and 4 were made from 2, 5 names a worktree no longer listed,
 * 2 has none, so the sidebar tree sees a listed parent, an unknown one and none. */
function parentOf(pid: string, l: number): { parentId?: LocationId } {
  if (l === 3 || l === 4) return { parentId: locationId(`${pid}-l2`) };
  if (l === 5) return { parentId: locationId(`${pid}-l9`) };
  return {};
}

export function buildFixture(): Snapshot {
  const snap: Snapshot = { seq: 0, daemons: [], projects: [], locations: [], sessions: [] };
  for (let d = 1; d <= 2; d += 1) {
    const did = daemonId(`d${d}`);
    snap.daemons.push({ id: did, name: d === 1 ? "workstation" : "build-box", status: "online" });
    for (let p = 1; p <= 3; p += 1) {
      const pid = projectId(`d${d}-p${p}`);
      snap.projects.push({ id: pid, daemonId: did, name: `project-${d}${p}` });
      for (let l = 1; l <= 5; l += 1) {
        const lid = locationId(`${pid}-l${l}`);
        snap.locations.push({ id: lid, projectId: pid, name: l === 1 ? "main" : `feature-${l}`, branch: l === 1 ? "main" : `feature/${l}`, isDefault: l === 1, ...parentOf(pid, l) });
        for (let s = 1; s <= 2; s += 1) {
          const n = snap.sessions.length;
          snap.sessions.push({
            id: sessionId(`${lid}-s${s}`),
            locationId: lid,
            name: `session ${n + 1}`,
            kind: s === 1 ? "structured" : "terminal",
            state: STATES[n % STATES.length]!,
          });
        }
      }
    }
  }
  addRunsWorktree(snap);
  return snap;
}

/** The Runs screen's worktree (#1956): `d1-p1-l2` already holds an idle and an error session; four more
 * make two working, one waiting, one idle, one error and one stopped. Appended, so the cycle of the
 * others is unchanged. */
function addRunsWorktree(snap: Snapshot) {
  const lid = locationId("d1-p1-l2");
  const more: [SessionState, "structured" | "terminal"][] = [
    ["working", "structured"],
    ["working", "terminal"],
    ["waiting", "structured"],
    ["stopped", "terminal"],
  ];
  more.forEach(([state, kind], i) => {
    snap.sessions.push({ id: sessionId(`${lid}-s${i + 3}`), locationId: lid, name: `session ${snap.sessions.length + 1}`, kind, state });
  });
}

/** The session that reports its own command list on open (#2351 T026): the first structured one. */
export const COMMANDS_SESSION = "d1-p1-l1-s1";

/** Its list, as a Claude Code with project skills reports it: two skills with descriptions, a skill and
 * a custom command both named `review`, a command Claude Code itself marks terminal-only (`doctor`),
 * one the fixed list knows (`config`, with its alias) and an app command (`model`) the menu leaves out. */
export const MOCK_COMMANDS: SessionCommand[] = [
  { name: "speckit-autopilot", kind: "skill", description: "Run a feature end to end with as little involvement as possible" },
  { name: "orchestrator-bot", kind: "skill", description: "Organize work across projects and worktrees" },
  { name: "review", kind: "skill", description: "Review the current diff" },
  { name: "review", kind: "custom", description: "The project's review checklist" },
  { name: "clear", kind: "built_in", description: "Clear the conversation" },
  { name: "compact", kind: "built_in", description: "Summarize the conversation so far" },
  { name: "doctor", kind: "built_in", terminal_only: "cli" },
  { name: "config", kind: "built_in", aliases: ["settings"], terminal_only: "config" },
  { name: "model", kind: "app" },
];

/** A short canned conversation for any session of the mock (FR-014b). */
export function mockContent(id: string): ContentEntry[] {
  return [
    { seq: 1, role: "system", kind: "raw", text: `{"type":"system","subtype":"init","session_id":"${id}","model":"claude-mock"}` },
    { seq: 2, role: "user", kind: "text", text: `Hello from ${id}` },
    { seq: 3, role: "assistant", kind: "thinking", text: "The user says hello; ask what to do." },
    { seq: 4, role: "assistant", kind: "text", text: "Hello. What shall we do?" },
  ];
}

/** `held` as a transcript opened with or without `raw` shows it, each entry with its `seq` in
 * `held`: without `raw`, thinking and raw lines are left out and the rest numbered from 1, as
 * the orchestrator numbers them (#2061 T266). */
export function shownContent(held: ContentEntry[], raw: boolean): [number, ContentEntry][] {
  if (raw) return held.map((e) => [e.seq, e]);
  return held.filter((e) => e.kind !== "thinking" && e.kind !== "raw").map((e, i) => [e.seq, { ...e, seq: i + 1 }]);
}

const HUNK_LINES = (n: number) => Array.from({ length: n }, (_, i) => ({ kind: "added" as const, new: i + 1, text: `line ${i + 1}` }));

/** The mock's changes of one location (#2098): the project root is against `HEAD`, a worktree against `main`. */
export function mockChanges(isRoot: boolean): ChangeList {
  if (isRoot) {
    const files: ChangedFile[] = [{ path: "notes.txt", status: "added", untracked: true, added: 3, removed: 0, binary: false, large: false }];
    return { branch: "main", base: { kind: "head" }, files, total: 1, omitted: 0 };
  }
  const files: ChangedFile[] = [
    { path: "docs/guide.md", status: "added", untracked: true, added: 12, removed: 0, binary: false, large: false },
    { path: "lib/renamed.ts", from: "lib/old.ts", status: "renamed", untracked: false, added: 1, removed: 1, binary: false, large: false },
    { path: "src/app.ts", status: "modified", untracked: false, added: 4, removed: 2, binary: false, large: false },
    { path: "src/gone.ts", status: "deleted", untracked: false, added: 0, removed: 9, binary: false, large: false },
    { path: "assets/logo.png", status: "modified", untracked: false, added: 0, removed: 0, binary: true, large: false },
    { path: "data/big.json", status: "modified", untracked: false, added: 90000, removed: 10, binary: false, large: true },
  ];
  return { branch: "feature", base: { kind: "merge_base", branch: "main" }, ahead: 2, behind: 1, files, total: files.length, omitted: 0 };
}

/** The mock's pull request files (#2061 M5e5): the branch's committed changes, none untracked. */
export function mockPrChanges(): PrChangeList {
  const files = mockChanges(false).files.filter((f) => !f.untracked);
  return { files, total: files.length, omitted: 0 };
}

/** The mock's diff of one path (#2098): binary and over-size files answer as the daemon does, an unlisted path is unchanged. */
export function mockDiff(path: string, forceLarge: boolean): FileDiff {
  if (path === "assets/logo.png") return { kind: "binary" };
  if (path === "data/big.json" && !forceLarge) return { kind: "too_large", added: 90000, removed: 10 };
  if (path === "src/app.ts") {
    const lines: DiffLine[] = [
      { kind: "context", old: 1, new: 1, text: "import { run } from './run';" },
      { kind: "removed", old: 2, text: "run(1);" },
      { kind: "added", new: 2, text: "run(2);" },
      { kind: "context", old: 3, new: 3, text: "" },
    ];
    return { kind: "text", hunks: [{ oldStart: 1, oldLen: 3, newStart: 1, newLen: 3, section: "", lines, oldNoNewline: false, newNoNewline: false }] };
  }
  if (path === "docs/guide.md" || path === "notes.txt" || path === "data/big.json") {
    return { kind: "text", hunks: [{ oldStart: 0, oldLen: 0, newStart: 1, newLen: 3, section: "", lines: HUNK_LINES(3), oldNoNewline: false, newNoNewline: false }] };
  }
  return { kind: "text", hunks: [] };
}
