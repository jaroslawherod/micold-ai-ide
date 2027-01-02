// The mock orchestrator and auth service (FR-005), for dev, tests and the Playwright harness only.
// The production export must never contain this module: the bundle check (scripts/checks/
// bundle-check.mjs) fails on the sentinel below.
import { ApiError, CLAUDE_STATE_CAPABILITY, JIRA_TOKEN_CREDENTIAL, createAuthSession, type Api, type AuthFailureReason, type AuthSession, type ChangeList, type FileDiff, type ContentEntry, type EarlierEntries, type TranscriptOptions, type DaemonSettings, type DaemonStartup, type DaemonEnvAllowlist, type DaemonStartupScript, type StartupScript, type PlanUsage, type ReviewComment, type ReviewEdit, type ReviewEntry, type ReviewMark, type GithubTokensState, type GithubTokenEntry, type HeldTokenEntry, type InterruptedTaskEntry, type UpstreamEntry, type UpstreamAuth, type RegistryProjectEntry, type RepositoryEntry, type CoordinatorView, type CoordinatorChoicesWire, type QuestionRow, type ProposalOutcome, type RoomAnswer, type WorkerChangeRow, type WorkerProposal, type WorkerSettingRow, type WorkerSettingsView, type ImplementationRules, type TaskRow, type FirstLacks, type FirstRoom, type RoomKind, type Taker, type TaskPlan, type Phase, type KanbanOverride, type ProjectBoard, type ProjectJiraSettings, type LabelType, type IssueRow, type LocationReviewRow, type PullRequestBadge, type TicketRow, type PermissionPrompt, type PermissionResolution, type PendingConfirmation, type SessionCommand, type SessionInputView, type SetupEvent, type SetupRun, type TerminalEvent, type TranscriptEvent, type Unsubscribe, type DaemonCert, type EnrollmentToken, type UserRole, type UserIdentity, type CallerRole, type KindSettings, type ProvisionStep, type ProvisionedSummary, type ProvisionerKind, type StartStep, type ProvisionSaveResult, type ChildRow, type PrRow, type WorkerPodView, type WorkerLoss, type CoordinatorRemoveResult, type WorkerDiscardResult, type TaskSteps, type ProjectFlow, type CoordinatorRow, type CoordinatorSettingsRow, type SettingCoordinator, type SettingInForce, type TaskSettingRow, type Approval, type ApprovalChange, type ApprovalConfirmation, type ApprovalPreview } from "../api";
import { type LocationId, locationId as toLocationId, projectId as toProjectId, sessionId as toSessionId, type SessionId } from "../types";
import type { AuthProvider, Change, CloneReason, ConnectionState, DaemonId, ProjectClone, ProjectId, Session, Snapshot } from "../types";
import type { DecidedHead, ClaudeStateReport, MemorySnapshot, RepositoryView } from "../generated/client-api";
import { modelValues } from "../model";
import { applyChanges } from "../order";
import { parsePromptTemplate } from "../promptTemplate";
import { buildFixture, mockChanges, mockDiff, mockLargeDiff, mockContent, mockPrChanges, shownContent } from "./fixture";
import { applyMarks, markKey, MOCK_NOTHING, MOCK_REMOVED_COORDINATOR, MOCK_ROWS, MOCK_RULES, type MockMarks, mockCoordinatorTokenUse, mockNothingSession, mockNothingView, mockProjectTokenUse, mockTokenUse } from "./tokenUse";

/** How long the mock's start stays on each step (#1957), so a test can walk it with a timer. */
export const MOCK_PROVISION_STEP_MS = 200;
const PROVISION_STEPS: ProvisionStep[] = ["create_secrets", "create_volume", "create_pod", "await_pod", "await_link", "version_check"];

export const MOCK_SENTINEL = "__MICOLD_MOCK__";

/** As the orchestrator's `content::window` (#3522): the newest `tail` main-agent entries and all
 * from `from` on, no subagent entry or tool result without its call, and what was left out. */
function windowOf(entries: ContentEntry[], options: TranscriptOptions | undefined): { entries: ContentEntry[]; earlier?: EarlierEntries } {
  if (!options?.tail) return { entries };
  const main = entries.filter((e) => !e.parent_tool_use_id);
  const first = main[main.length - options.tail];
  let start = first ? entries.indexOf(first) : 0;
  const from = options.from;
  if (from !== undefined) start = Math.min(start, entries.filter((e) => e.seq < from).length);
  const calls = new Map<string, number>();
  entries.forEach((e, i) => {
    if (e.kind === "tool_call" && e.tool_use_id && !calls.has(e.tool_use_id)) calls.set(e.tool_use_id, i);
  });
  for (let i = entries.length - 1; i >= start; i--) {
    const e = entries[i]!;
    for (const id of [e.parent_tool_use_id, e.kind === "tool_result" ? e.tool_use_id : undefined]) {
      const call = id ? calls.get(id) : undefined;
      if (call !== undefined) start = Math.min(start, call);
    }
  }
  if (start === 0) return { entries };
  const left = entries.slice(0, start);
  const seen = new Map(left.flatMap((e) => (e.kind === "tool_call" && e.tool_use_id ? [[e.tool_use_id, e.text.split(" ")[0]] as const] : [])));
  const turns = left.flatMap((e) => (e.usage ? [e.usage] : []));
  const usage = turns.length ? { input_tokens: turns.reduce((n, u) => n + (u.input_tokens ?? 0), 0), output_tokens: turns.reduce((n, u) => n + (u.output_tokens ?? 0), 0), cost_usd: turns.reduce<number | null>((c, u) => u.cost_usd ?? c, null) } : null;
  return {
    entries: entries.slice(start),
    earlier: {
      entries: left.filter((e) => !e.parent_tool_use_id).length,
      tool_calls: seen.size,
      subagents: [...seen.values()].filter((name) => name === "Task" || name === "Agent").length,
      usage,
      sent: left.filter((e) => e.role === "user" && e.kind === "text" && !e.parent_tool_use_id),
    },
  };
}

/** A repository's label as the orchestrator gives it (#2778, `repository_label`): the URL's last segment, `.git` dropped, lower case, `-2`, `-3` on a clash. */
function mockRepositoryLabel(url: string, taken: readonly RepositoryEntry[]): string {
  const base = (url.replace(/\/+$/, "").split(/[/:]/).pop() ?? "repo").replace(/\.git$/, "").toLowerCase() || "repo";
  const used = new Set(taken.map((r) => r.label));
  if (!used.has(base)) return base;
  let n = 2;
  while (used.has(`${base}-${n}`)) n += 1;
  return `${base}-${n}`;
}

function repositoryToWire(r: RepositoryEntry): RepositoryView {
  return { id: r.id, label: r.label, harness: r.harness, ...(r.url ? { url: r.url } : {}), ...(r.defaultBranch ? { default_branch: r.defaultBranch } : {}) };
}

export type ChangeInput = Change extends infer C ? (C extends Change ? Omit<C, "seq"> : never) : never;

export type SignInOutcome = "signedIn" | AuthFailureReason;

export interface MockControl {
  /** The names of the orchestrator requests sent since the last look, in order; a subscription is none (#3109 FR-014). */
  requestLog(): string[];
  /** Holds back the answers of these orchestrator requests, by name, until `releaseRequests`; replaces the last hold's names (#3109 FR-014). */
  holdRequests(names: readonly string[]): void;
  /** Gives the answers held back, and holds none any more. */
  releaseRequests(): void;
  /** Sets the provisioner kinds `listProvisioners` answers (default: kubernetes offered) (#1957). */
  setProvisionerKinds(kinds: ProvisionerKind[]): void;
  /** The next provisioned start ends `failed` at `step` with `cause` (once; `null` clears it) (#1957). */
  failProvisionStart(failure: { step: ProvisionStep; cause: string; reason?: string } | null): void;
  /** Sets the active sessions of a provisioned daemon: a stop asks to confirm them (#1957 FR-006). */
  setProvisionedSessions(daemon: string, sessions: string[]): void;
  pushChange(change: ChangeInput): void;
  /** A question as the orchestrator holds it now: what its answer became (#2989). */
  question(requestId: string): QuestionRow | undefined;
  pushBatch(changes: ChangeInput[]): void;
  /** Sets how a project's workers run and its changes, and says so in the feed, as an administrator's or another window's change does (#2996). */
  setWorkerSettings(project: string, view: Partial<Pick<WorkerSettingsView, "settings" | "changes">>): void;
  /** Puts these changes before the next answer to a proposal, as when another one crosses it (#2996 FR-016). */
  crossNextAnswer(changes: ChangeInput[]): void;
  /** Writes a file of a coordinator's state area as the coordinator itself does (#3160). */
  setStateFile(coordinator: string, path: string, content: string): void;
  /** Sets a project's implementation rules as another window does (#3160). */
  setRules(project: string, text: string): void;
  /** While set, every state file request is refused with this reason (#3160); `null` ends it. */
  failStateFiles(reason: string | null): void;
  /** While set, a confirmation and a revert answer `not_written` for this reason (#2996); `null` ends it. */
  failWorkerChanges(why: string | null): void;
  /** A coordinator starts a worker, on `model` when it names one (`"default"`: the AI CLI's own), else as a real start resolves it (#2992). */
  startWorker(coordinator: string, model?: string): void;
  setProviders(providers: AuthProvider[]): void;
  /** What the next sign-in ends in (FR-023): a session, or any failure the real sign-in can report. */
  setSignInOutcome(outcome: SignInOutcome): void;
  expireSession(): void;
  dropConnection(): void;
  goOffline(): void;
  restoreConnection(): void;
  /** The signed-in caller's role from now on (#1736 R4); notifies `caller` subscribers. */
  setRole(role: CallerRole): void;
  /** Ends a project's clone by URL (#2081): ready with its root worktree, or failed for `reason`. */
  finishClone(project: ProjectId, reason?: CloneReason): void;
  /** Sets what the daemon holds (#2126 M6); `null` makes it a daemon too old to report it (`unsupported`, the default). */
  setHeldTokens(daemon: DaemonId, tokens: HeldTokenEntry[] | null): void;
  /** Sets the tasks a daemon restart interrupted (#2126 M9). */
  setInterruptedTasks(tasks: InterruptedTaskEntry[]): void;
  /** Makes the mock daemon refuse to save settings and the label mapping (`io_failed`), or stop (#2061 M5d). */
  failSettingsSave(fail: boolean): void;
  /** The orchestrator closes the socket 4429, an upgrade over the per-address limit: the connection reconnects, rate limited (#1742 US2.6). */
  dropConnectionRateLimited(): void;
  /** The orchestrator says `going_away` and closes 1012: the connection redials at once and reconnects, with nothing shown (#1742 US3). */
  goingAway(): void;
  /** Answers the next enrollment-token request, or project added by its URL, with the `rate_limited` refusal of the session request limit (#1742 US2.6). */
  rateLimitNext(): void;
  /** Holds every terminal opened from now on in `opening` (no `opened` event) until `releaseTerminalOpen` (#2232 FR-003). */
  holdTerminalOpen(): void;
  /** Ends the hold: each held terminal opens, or is `refused` (a failed open). */
  releaseTerminalOpen(outcome: "open" | "refused"): void;
  /** Stores a prompt template as written on the daemon's machine, past the orchestrator's parse check: a bad one renders nothing (1161 FR-013). */
  storePromptTemplate(daemon: DaemonId, text: string): void;
  /** An agent asks the user to confirm a destructive tool (#2284): every `onConfirmations` listener gets the list with it; returns its id. */
  requestConfirmation(confirmation: Omit<PendingConfirmation, "id" | "expiresInMs" | "selfTargeted" | "retained"> & Partial<Pick<PendingConfirmation, "expiresInMs" | "selfTargeted" | "retained">>): number;
  /** The answers given through `answerConfirmation`, in order. */
  confirmationAnswers(): { id: number; allow: boolean }[];
  /** Sets the plan usage the mock daemon holds (`null`: none), as the status bar reads it (#2061 M6c2). */
  setPlanUsage(daemon: DaemonId, usage: PlanUsage | null): void;
  /** Sets the names a daemon reported in its one-time upgrade notice (#2175, FR-046); none clears it. */
  setEnvNotice(daemon: DaemonId, names: string[]): void;
  /** Sets the memory state a daemon reports (#2383, FR-013); `null` clears it. */
  setMemory(daemon: DaemonId, memory: MemorySnapshot | null): void;
  /** Marks a session "lost to OOM" and/or "waiting for memory", as a daemon restart after an OOM kill does (#2383); the feed upserts it. */
  setSessionMemoryState(session: SessionId, state: { lostToOom?: boolean; waitingForMemory?: boolean }): void;
  /** A session reports its command list (#2351): the next transcript open carries it and the open ones
   * get it pushed. `null`: it has reported none, as from an older orchestrator (nothing is pushed). */
  reportCommands(session: SessionId, commands: SessionCommand[] | null): void;
  /** Gives a session a long existing history of `LONG_TRANSCRIPT_ENTRIES` entries (prompts, replies, tool calls and results) that ends with the reply "Echo: long history" and a finished turn, as a session opened long after it ran has (#2249). */
  seedLongTranscript(session: SessionId): void;
  /** Makes the diff of `src/app.ts` `lines` added lines long, in hunks of 500 (#2370). */
  seedLargeDiff(lines: number): void;
  /** Adds one reply of about `chars` characters of markdown to a session's history (#2557). */
  seedLargeMessage(session: SessionId, chars: number): void;
  /** Gives a session a 30-entry history of one prompt, then ten tool calls each answered by a result, with a text entry before most of them (2296 SC-001). */
  seedToolRun(session: SessionId): void;
  /** Ends a session's transcript with a `closed` event, as when its session leaves the feed, without removing the session row (2296 header pill). */
  endTranscript(session: SessionId): void;
  /** Gives a session the tool-card edge cases: a call that never gets a result, a result whose call is not in the history, a failed result, and a truncated one (2296 FR-003). */
  seedToolEdgeCases(session: SessionId): void;
  /** Adds a child whose worker waits for room for a larger pod, with its last size known (#3079). */
  seedWaitingWorker(unit: string): void;
  /** Adds `count` finished workers to `coord-1`, each with its done task and merged pull request (#3549). */
  seedHistory(count: number): void;
  /** Sets what `proposalRoom` answers for a proposal (#3079); `unavailable` fails the request. Unset, it is `unknown`. */
  setProposalRoom(proposal: string, answer: RoomAnswer | "not_a_larger_size" | "unavailable"): void;
  /** Adds prompts to a session's transcript as another window sends them, with no reply (2376). */
  addPrompts(session: SessionId, texts: string[]): void;
  /** Empties a session's transcript, as that of a session nothing was sent to (2376). */
  clearTranscript(session: SessionId): void;
  /** Sets a session's turn, hold and waiting messages, and tells its open transcripts (#3001). */
  setSessionInput(session: SessionId, input: SessionInputView): void;
  /** Leaves every later stop of a turn asked for, as an agent that does not stop: the test sets `overdue` itself (#3001). */
  ignoreStops(): void;
  /** Asks permission for a tool with this input, its preview cut after `cutAt` characters; the prompt's id (#3001). */
  askPermission(session: SessionId, ask: { tool: string; input: string; cutAt: number }): number;
  /** Resolves a prompt of `askPermission` as another window's answer does (#3001). */
  resolvePermission(session: SessionId, prompt: number, resolution: PermissionResolution): void;
  /** Refuses the next prompt of any session: it is not in the transcript (2376). */
  refuseNextPrompt(): void;
  /** Marks every working-tree draft of `location` sent, as `sendReview` does, without the session. */
  markReviewSent(location: LocationId): void;
  /** Makes the signed-in user a non-Owner: every enrollment request is refused `forbidden` (#1729 FR-019). */
  setOwner(owner: boolean): void;
  /** Sets the plan `getTaskPlan` reads for a task (#2814 FR-021); the task's row is pushed apart. */
  setTaskPlan(task: string, plan: TaskPlan): void;
  /** Sets the steps `getTaskSteps` reads for a task (#3061), a promise for an answer that takes its time; those of any other task are not known. */
  setTaskSteps(task: string, steps: TaskSteps | Promise<TaskSteps>): void;
  /** Sets what `getProjectFlow` answers for a project (#3061): the flow, a promise for an answer that takes its time, or a function for one that is made at each reading. A project without one has the light flow and no files of its own. */
  setProjectFlow(project: string, flow: MockProjectFlow): void;
  /** The pull requests, by key, that wait for a review a rule of GitHub requires (#2814 FR-044). */
  setReviewRequired(prs: string[]): void;
}

/** What `getProjectFlow` of the mock answers for a project. */
export type MockProjectFlow = ProjectFlow | Promise<ProjectFlow> | (() => Promise<ProjectFlow>);

/** The light preset's flow, which a project without flow files has. */
function lightFlow(repository: string): ProjectFlow {
  const actions: [string, string, string?][] = [
    ["ready", "todo", "prompt"],
    ["write-plan", "plan", "prompt"],
    ["build", "implement", "prompt"],
    ["review", "implement", "review"],
    ["open-pr", "implement", "prompt"],
    ["hand-off", "done", "prompt"],
  ];
  return {
    kind: "combined",
    commit: "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d",
    repository,
    has_files: false,
    worker_prompt: "none",
    actions: actions.map(([action, column, kind = "prompt"]) => ({
      action,
      column,
      steps: [{ id: `${action}/1`, name: action, kind, layer: "preset", part: "default", paths: [], labels: [] }],
    })),
    warnings: [],
  };
}

const DEFAULT_PROVIDERS: AuthProvider[] = [
  { id: "github", name: "GitHub", configured: true },
  { id: "google", name: "Google", configured: true },
  { id: "gitlab", name: "GitLab", configured: false },
];

let tokenCounter = 0;

/** A transparent one-pixel PNG. */
const MOCK_PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

/** What the mock's daemon details report (#2061 M5g3a). */
export const MOCK_PROTOCOL_VERSION = 116;
const MOCK_LAST_SEEN = 1_700_000_000;
/** The mock's clock for enrollment tokens and certificates (Unix seconds), and the orchestrator it names (#1729). */
const MOCK_NOW = 1_700_000_000;
const MOCK_ENROLL_BASE = "https://orchestrator.example:8443";
const MOCK_CA_SHA256 = "3f1c9a5e7d2b84c6a0e91f35d7b2c48e6a1f0d93b5c7e2a84d6f1b30c9e5a712";
/** The Jira settings the mock stores (#2126 M8): https only, as the orchestrator and the daemon check them; a blank part is unset. */
function mockJira(jira: ProjectJiraSettings): ProjectJiraSettings {
  const https = (v: string) => /^https:\/\/[^\s/]+/.test(v.trim());
  const c = jira.connection;
  if (c && (!https(c.site) || c.projectKey.trim() === "" || !/^[^\s@]+@[^\s@]+$/.test(c.email.trim()))) throw new ApiError("refused");
  const baseUrl = jira.baseUrl?.trim() ? jira.baseUrl.trim() : null;
  if (baseUrl !== null && !https(baseUrl)) throw new ApiError("refused");
  return { connection: c ? { site: c.site.trim().replace(/\/+$/, ""), projectKey: c.projectKey.trim(), email: c.email.trim() } : null, baseUrl };
}

/** The names the mock refuses on an allowlist, as the orchestrator does (core `session_env::is_reserved_env_name`). */
/** The orchestrator's rule (core `session_env`): trimmed, blanks and repeats dropped, a malformed or reserved name refused. */
function mockEnvNames(raw: readonly string[]): string[] {
  const names: string[] = [];
  for (const item of raw) {
    const name = item.trim();
    if (name === "" || names.includes(name)) continue;
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) throw new ApiError("env_name_invalid");
    if (MOCK_RESERVED_ENV.test(name)) throw new ApiError("env_reserved");
    names.push(name);
  }
  return names;
}

const MOCK_RESERVED_ENV = /^(PATH|HOME|TERM|GH_TOKEN|GITHUB_TOKEN|GIT_ASKPASS|GIT_TERMINAL_PROMPT|GIT_SSH_COMMAND|GIT_CONFIG_.*|MICOLD_.*)$/;
/** How long a reconnected mock daemon stays offline. */
const MOCK_RECONNECT_MS = 300;

/** The longest default prompt a project may hold (`MAX_PROJECT_PROMPT_CHARS`, #2277). */
const MOCK_PROMPT_MAX = 8000;

/** A project's default prompt as the orchestrator stores it (#2277, FR-016, FR-018): the daemon-wide default's rules plus the length; null or empty clears it. */
function mockProjectPrompt(text: string | null): string | null {
  if (text === null || text === "") return null;
  const parsed = parsePromptTemplate(text);
  if (!parsed.ok) throw new ApiError("refused", parsed.problem.kind === "unknown" ? "unknown_placeholder" : "unbalanced_brace");
  if ([...text].length > MOCK_PROMPT_MAX) throw new ApiError("refused", "too_long");
  return text;
}

/** A daemon's defaults: the project switches on but Jira and terminal history. */
const DEFAULT_SETTINGS: DaemonSettings = { pullRequests: true, githubIssues: true, jira: false, worktreeGuard: true, saveTerminalHistory: false, defaultProvider: "claude_code", envIncludeEnabled: true, envIncludeScriptPath: "/home/user/.bashrc", envIncludeTimeoutSecs: 10, defaultPromptTemplate: "" };

/** The conventional-commit types a label mapping may name (`ConventionalType`). */
const COMMIT_TYPES: readonly string[] = ["feat", "fix", "chore", "docs", "refactor", "test", "build", "ci", "perf", "style"];

/** The daemon's default label mapping (`issue_types::default_mapping`). */
const DEFAULT_LABEL_MAPPING: LabelType[] = [
  { label: "bug", type: "fix" },
  { label: "enhancement", type: "feat" },
  { label: "documentation", type: "docs" },
];

const MOCK_ISSUES: IssueRow[] = [
  { number: 42, title: "Login crashes on an empty password", labels: ["bug"], author: "ana", updatedAt: "2026-11-30T10:00:00Z", body: "Submitting an empty password crashes the login form." },
  { number: 41, title: "Add a dark theme", labels: ["enhancement"], author: "ben", updatedAt: "2026-11-29T10:00:00Z" },
  { number: 37, title: "Document the setup scripts", labels: ["documentation"], author: "cy", updatedAt: "2026-11-20T10:00:00Z" },
];

const MOCK_TICKETS: TicketRow[] = [
  { key: "ABC-7", number: 7, title: "Login fails on an empty password", labels: [], author: "Ada", updatedAt: "2026-12-01T10:00:00.000+0000", typeName: "Bug" },
  { key: "ABC-12", number: 12, title: "Write the setup guide", labels: ["documentation"], author: "Bo", updatedAt: "2026-11-30T10:00:00.000+0000", typeName: "Story" },
];

/** Pull requests the mock's worktrees cycle through; `number` and `url` are set per row. */
const MOCK_PULL_REQUESTS: Omit<PullRequestBadge, "number" | "url">[] = [
  { title: "Work in progress", state: "draft", checks: "pending", review: "none", conflict: false },
  { title: "Ready for review", state: "open", checks: "passing", review: "review_required", conflict: false },
  { title: "Needs a fix", state: "open", checks: "failing", review: "changes_requested", conflict: true },
  { title: "Shipped", state: "merged", checks: "none", review: "approved", conflict: false },
];

/** What a project's workers get before anything was confirmed (#2996): the template's sizes, the CLI's own model and effort. */
const MOCK_WORKER_SETTINGS: readonly WorkerSettingRow[] = [
  { setting: "memory", value: "4Gi", source: "template", allowed: { min: "1Gi", max: "8Gi" } },
  { setting: "memory_request", value: "4Gi", source: "memory_limit", allowed: { min: "1Gi", max: "8Gi" } },
  { setting: "cpu", value: "2", source: "template", allowed: { min: "500m", max: "4" } },
  { setting: "model", value: "default", source: "default" },
  { setting: "effort", value: "default", source: "default" },
];

/** Whether the memory `a` is less than `b`, both a quantity such as `1536Mi` or `8Gi`. */
const lessMemory = (a: string, b: string): boolean => {
  const mib = (quantity: string) => Number.parseFloat(quantity) * (quantity.endsWith("Gi") ? 1024 : 1);
  return mib(a) < mib(b);
};

/** The changes in one answer, as the orchestrator's. */
const WORKER_CHANGES_PAGE = 50;

/** How many entries `seedLongTranscript` adds. */
export const LONG_TRANSCRIPT_ENTRIES = 1500;

/** The id of the daemon of a mock that starts as a fresh install (`?mock-daemons=waiting`). */
export const MOCK_MADE_DAEMON = "prov-mock1";

/** That daemon's row: starting, failed to start, or stopped by a person. */
function madeDaemon(mode: "waiting" | "failed" | "none"): ProvisionedSummary {
  const row = { id: MOCK_MADE_DAEMON, name: "daemon-mock", kind: "kubernetes" as const };
  if (mode === "none") return { ...row, desired: "stopped", state: "stopped" };
  if (mode === "waiting") return { ...row, desired: "running", state: "starting", step: "create_pod" };
  return { ...row, desired: "running", state: "failed", failure: { step: "await_pod", cause: "image_pull", reason: "the image registry.example/daemon:1 cannot be pulled", elapsed_ms: 1000 } };
}

export function createMockApi(): { api: Api; control: MockControl } {
  let largeDiffLines = 0;
  // Used at runtime, so no minifier can drop the string the bundle check looks for.
  (globalThis as Record<string, unknown>)[MOCK_SENTINEL] = true;
  let snap: Snapshot = { ...buildFixture(), defaultModels: { coordinator: null, worker: null } };
  // `?mock-daemons=offline`: every daemon starts offline, so a flow with no daemon online can be driven (#2198 FR-009).
  // `waiting`, `failed` and `none`: a fresh install whose one daemon (`MOCK_MADE_DAEMON`) starts, failed to start or was stopped (#3074).
  const mode = typeof globalThis.location === "undefined" ? null : new URLSearchParams(globalThis.location.search).get("mock-daemons");
  if (mode === "offline") snap = { ...snap, daemons: snap.daemons.map((d) => ({ ...d, status: "offline" as const })) };
  else if (mode === "waiting" || mode === "failed" || mode === "none") snap = { ...snap, daemons: [], projects: [], locations: [], sessions: [], provisioned: [madeDaemon(mode)] };
  // `?mock-coordinators=<name>,<name>`: running coordinators (`coord-1`, ...) that a reload finds again (#2989).
  const seeded = (typeof globalThis.location === "undefined" ? "" : (new URLSearchParams(globalThis.location.search).get("mock-coordinators") ?? "")).split(",").filter(Boolean);
  if (seeded.length > 0) {
    const coordinators = seeded.map((name, i) => ({ id: `coord-${i + 1}`, name, projects: ["remote:github.com/acme-org/app"], runtime: { attempts: 0, state: "running", session: snap.sessions[i]?.id ?? null } }));
    snap = { ...snap, coordinators };
  }
  const log: Change[] = [];
  const feeds = new Set<(b: Change[]) => void>();
  const connListeners = new Set<(s: ConnectionState) => void>();
  // The mock signs everyone in as owner, so the existing tests run unchanged (#1736 R4).
  let role: CallerRole = "owner";
  const roleListeners = new Set<(r: CallerRole) => void>();
  const lostListeners = new Set<() => void>();
  let connection: ConnectionState = { kind: "connected" };
  let providers = DEFAULT_PROVIDERS.map((p) => ({ ...p }));
  let outcome: SignInOutcome = "signedIn";
  let session: AuthSession | null = null;
  let created = 0;
  let added = 0;
  // Daemon settings, Jira tokens and label mappings (#2061 M5d); a daemon not changed has the defaults.
  const settings = new Map<DaemonId, DaemonSettings>();
  const settingsOf = (daemon: DaemonId) => settings.get(daemon) ?? { ...DEFAULT_SETTINGS };
  const jiraTokens = new Set<ProjectId>();
  // Setup (#2061 M6a2): a command with "fail" ends failed, one with "sleep" keeps running until stopped, any other succeeds.
  const setupCommands = new Map<ProjectId, string>();
  const setupRuns = new Map<LocationId, { run: SetupRun; lines: string[] }>();
  const setupFollowers = new Map<LocationId, Set<(e: SetupEvent) => void>>();
  let nextSetupRun = 1;
  const setupTell = (location: LocationId, event: SetupEvent) => {
    for (const cb of [...(setupFollowers.get(location) ?? [])]) cb(event);
  };
  const setupEnd = (location: LocationId, state: SetupRun["state"], reason: string) => {
    const held = setupRuns.get(location);
    if (!held) return;
    held.lines.push(reason);
    held.run = { ...held.run, state, reason, endedAt: held.run.startedAt + 1, outputLines: held.lines.length };
    setupTell(location, { type: "output", run: held.run.id, firstLine: held.lines.length - 1, lines: [reason], dropped: 0 });
    setupTell(location, { type: "changed", run: { ...held.run } });
  };
  // How each project's workers run (#2996): the settings and changes that a confirmation or a revert left.
  const workerTuning = new Map<string, Pick<WorkerSettingsView, "settings" | "changes">>();
  let proposalFailure: string | null = null;
  const proposalRooms = new Map<string, RoomAnswer | "not_a_larger_size" | "unavailable">();
  // A coordinator's state area and a project's rules (#3160). A version is the text's own, so it changes with it.
  const stateAreas = new Map<string, Map<string, string>>();
  const stateRules = new Map<string, string>();
  let stateFailure: string | null = null;
  const versionOf = (text: string) => `v${text.length}:${[...text].reduce((h, c) => (Math.imul(h, 31) + c.codePointAt(0)!) | 0, 7)}`;
  const areaOf = (coordinator: string) => {
    if (stateFailure !== null) throw new ApiError("refused", stateFailure);
    if (!stateAreas.has(coordinator)) {
      stateAreas.set(coordinator, new Map([
        ["coordinator.toml", `id = "${coordinator}"\n`],
        ["decisions.md", ""],
        ["ledger.md", "# Ledger\n"],
        ["memory.md", ""],
      ]));
    }
    return stateAreas.get(coordinator)!;
  };
  const writable = (path: string) => path === "memory.md" || path === "decisions.md" || /^notes\/[^.][^\\]*$/.test(path);
  const rulesOf = (project: string): ImplementationRules => {
    const text = stateRules.get(project) ?? "";
    return { project, text, version: versionOf(text) };
  };
  let crossing: ChangeInput[] = [];
  let workerChanges = 0;
  const workersOf = (project: string) => {
    if (!workerTuning.has(project)) workerTuning.set(project, { settings: MOCK_WORKER_SETTINGS.map((s) => ({ ...s })), changes: [] });
    return workerTuning.get(project)!;
  };
  const markWorkers = (project: string) => pushBatch([{ kind: "upsert", entity: { type: "worker-settings", value: { project, revision: `r${++workerChanges}` } } }]);
  // The memory request that each project has of its own (#3110), which a smaller limit cuts and does not end.
  const ownRequests = new Map<string, string>();
  /** The request row beside the memory `limit`: the project's own up to that limit, else the limit. */
  const requestBeside = (row: WorkerSettingRow, limit: string, own: string | undefined): WorkerSettingRow => {
    const { mark: _was, ...rest } = row;
    if (own === undefined) return { ...rest, value: limit, source: "memory_limit" };
    return lessMemory(limit, own) ? { ...rest, value: limit, source: "project", mark: "cut_to_memory_limit" } : { ...rest, value: own, source: "project" };
  };
  /** What an open proposal says of the next pod, after another change of the project's memory. */
  const podsAfter = (project: string): ChangeInput[] => {
    const limit = workersOf(project).settings.find((s) => s.setting === "memory")?.value;
    if (limit === undefined) return [];
    const pod = (of: string, own: string | undefined) => ({ limit: of, request: own === undefined || lessMemory(of, own) ? of : own, follows: own === undefined });
    const own = ownRequests.get(project);
    return (snap.questions ?? []).flatMap((q) => {
      const p = q.proposal;
      if (!p?.memory || p.project !== project || p.state !== "open") return [];
      const next = p.setting === "memory" ? pod(p.new_value ?? MOCK_WORKER_SETTINGS[0]!.value, own) : pod(limit, p.new_value ?? undefined);
      return [{ kind: "upsert", entity: { type: "question", value: { ...q, proposal: { ...p, memory: { now: pod(limit, own), next } } } } }];
    });
  };
  const changeWorkers = (project: string, change: Pick<WorkerChangeRow, "setting" | "new_value" | "reason" | "coordinator" | "reverts">) => {
    const { settings, changes } = workersOf(project);
    // A text or a variable has no value of its own: the project has it or not.
    const base = MOCK_WORKER_SETTINGS.find((s) => s.setting === change.setting);
    const now = settings.find((s) => s.setting === change.setting);
    const ofRequest = change.setting === "memory_request";
    const old_value = ofRequest ? (ownRequests.get(project) ?? null) : now?.source === "project" ? now.value : null;
    if (ofRequest && change.new_value) ownRequests.set(project, change.new_value);
    else if (ofRequest) ownRequests.delete(project);
    const row: WorkerChangeRow = { ...change, id: `change-${++workerChanges}`, old_value, by: "you", at: Math.floor(Date.now() / 1000), in_force: true };
    const next: WorkerSettingRow | undefined = change.new_value ? { setting: change.setting, ...base, value: change.new_value, source: "project" } : base && { ...base };
    const changed = now ? settings.flatMap((s) => (s.setting !== change.setting ? [s] : next ? [next] : [])) : [...settings, ...(next ? [next] : [])];
    const limit = changed.find((s) => s.setting === "memory")?.value;
    workerTuning.set(project, {
      settings: changed.map((s) => (s.setting === "memory_request" && limit !== undefined ? requestBeside(s, limit, ownRequests.get(project)) : s)),
      changes: [row, ...changes.map((c) => (c.setting === change.setting ? { ...c, in_force: false } : c))],
    });
    markWorkers(project);
    if (ofRequest || change.setting === "memory") pushBatch(podsAfter(project));
  };
  /** What an answer to a proposal that is not open is told, as the orchestrator's `outcome_of`. */
  const lateOutcome = (p: WorkerProposal, question: QuestionRow): ProposalOutcome => {
    if (p.state === "withdrawn") return { outcome: "withdrawn" };
    if (p.state === "applying") return { outcome: "settling" };
    if (p.state === "outdated") return { outcome: "outdated", why: p.note ?? "" };
    if (p.state === "replaced") return { outcome: "replaced", by_proposal: (snap.questions ?? []).filter((q) => q.proposal?.state === "open" && q.proposal.project === p.project && q.proposal.setting === p.setting).at(-1)?.request_id ?? "" };
    return { outcome: "already_answered", by: question.answered_by?.name ?? "", answer: p.state };
  };
  const labelMappings = new Map<DaemonId, LabelType[]>();
  const envNotices = new Map<DaemonId, string[]>();
  const memories = new Map<DaemonId, MemorySnapshot>();
  const claudeStates = new Map<DaemonId, ClaudeStateReport>();
  const githubTokens = new Map<DaemonId, GithubTokensState>();
  // #2126 M6: what each daemon holds; a daemon with no entry is too old to report it.
  const heldTokens = new Map<DaemonId, HeldTokenEntry[]>();
  let interruptedTasks: InterruptedTaskEntry[] = [];
  // The orchestrator's named tokens (#2126): values are dropped, only "saved" is kept.
  let tokenStore: GithubTokenEntry[] = [];
  let tokenSerial = 0;
  const tokenCopy = () => tokenStore.map((t) => ({ ...t, mappedProjects: [...t.mappedProjects] }));
  // The orchestrator's upstream credentials (#2175): values are dropped, only "saved" is kept.
  let upstreamStore: UpstreamEntry[] = [];
  const upstreamCopy = () => upstreamStore.map((u) => ({ ...u, auth: { ...u.auth }, mappedProjects: [...u.mappedProjects] }));
  const upstreamChecked = (name: string | undefined, url: string | undefined, auth: UpstreamAuth | undefined, value: string | undefined) => {
    if (name !== undefined && !/^[A-Za-z0-9._-]{1,64}$/.test(name)) throw new ApiError("invalid_upstream_name");
    if (url !== undefined && !/^(https:\/\/|http:\/\/(localhost|127\.0\.0\.1)[:/])[^\s?#@]+$/.test(url)) throw new ApiError("invalid_upstream_url");
    if (auth !== undefined && !/^[A-Za-z0-9!#$%&'*+.^_`|~-]+$/.test(auth.header)) throw new ApiError("invalid_upstream_auth");
    if (value !== undefined && (value.trim() === "" || /\s/.test(value.trim()))) throw new ApiError("invalid_upstream_value");
  };
  // The orchestrator's project registry (#2126 M4): one project to map, with no daemon involved.
  // #2778: each project starts with one repository, its harness, labelled like the orchestrator's.
  let repositorySerial = 0;
  const firstRepository = (label: string): RepositoryEntry => ({ id: `repo-${++repositorySerial}`, label, url: null, defaultBranch: null, harness: true });
  const SEEDED_IDENTITY = "remote:github.com/acme-org/app";
  let registry: RegistryProjectEntry[] = [
    { identity: SEEDED_IDENTITY, name: "app", repositoryUrl: null, defaultBranch: null, gitIdentity: null, token: null, tokenChoice: "none", envAllowlist: [], jira: null, defaultPrompt: null, defaultPromptMax: MOCK_PROMPT_MAX, tracker: null, jiraTokenSaved: false, placements: [], repositories: [firstRepository("app")] },
  ];
  // #2277: the registry follows the sidebar. Each project the mock adds is placed in it; a forget
  // drops the placement, and the entry when nothing else is stored for it (data-model.md).
  const placedAt = new Map<string, { identity: string; daemon: string; path: string }>();
  const registryEntry = (identity: string): RegistryProjectEntry => {
    const name = identity.split(/[/:]/).filter((s) => s !== "").pop() ?? identity;
    return { identity, name, repositoryUrl: null, defaultBranch: null, gitIdentity: null, token: null, tokenChoice: "none", envAllowlist: [], jira: null, defaultPrompt: null, defaultPromptMax: MOCK_PROMPT_MAX, tracker: null, jiraTokenSaved: false, placements: [], repositories: [firstRepository(name)] };
  };
  const ensurePlaced = (project: string, identity: string, daemon: string, path: string) => {
    placedAt.set(project, { identity, daemon, path });
    let entry = registry.find((p) => p.identity === identity);
    if (!entry) {
      entry = registryEntry(identity);
      registry = [...registry, entry].sort((a, b) => a.identity.localeCompare(b.identity));
    }
    if (!entry.placements.some((x) => x.daemon === daemon && x.path === path)) {
      entry.placements = [...entry.placements, { daemon, path }].sort((a, b) => a.daemon.localeCompare(b.daemon) || a.path.localeCompare(b.path));
    }
  };
  // Set by `updateProject` (#2814): the board of a project shows what it has of its own.
  const hasLimits = (identity: string) => {
    const own = snap.projectBoards?.find((b) => b.project === identity)?.own;
    return Object.values({ ...own?.limits, ...own?.rules }).some((v) => v != null);
  };
  const storesNothing = (p: RegistryProjectEntry) =>
    !p.repositoryUrl && !p.defaultBranch && !p.gitIdentity && p.token === null && p.envAllowlist.length === 0 && !p.jira && p.defaultPrompt === null && p.tracker === null && !p.jiraTokenSaved && !upstreamStore.some((u) => u.mappedProjects.includes(p.identity)) && !hasLimits(p.identity);
  // #2814: what holds on each project's board. The mock keeps the values and nothing else: a test
  // pushes the items (`pushBatch`), and no rule here moves one.
  const mockBoard = (identity: string, own: KanbanOverride, requireApproval = snap.projectBoards?.find((b) => b.project === identity)?.require_approval ?? true, approvalSet = snap.projectBoards?.find((b) => b.project === identity)?.require_approval_set ?? false): ProjectBoard => {
    // A test sets the global default by pushing a board; a save keeps it.
    const autoStartDefault = snap.projectBoards?.find((b) => b.project === identity)?.auto_start_default ?? false;
    const value = <T,>(set: T | null | undefined, fallback: T): T => set ?? fallback;
    const { limits: l = {}, rules: r = {} } = own;
    return {
      project: identity,
      limits: { plan: value(l.plan, 3), implement: value(l.implement, 2), ci: value(l.ci, 6), review_ship: value(l.review_ship, 10) },
      rules: { max_ci_bounces: value(r.max_ci_bounces, 3), return_overflow: value(r.return_overflow, 1), review_reminder_hours: value(r.review_reminder_hours, 24), fast_path_label: value(r.fast_path_label, "fast-path"), no_checks_green: value(r.no_checks_green, false), auto_start: value(r.auto_start, autoStartDefault), max_waiting_in_plan: value(r.max_waiting_in_plan, 1) },
      own: { ...own },
      global_cap: 8,
      require_approval: requireApproval,
      require_approval_set: approvalSet,
      auto_start_default: autoStartDefault,
    };
  };
  const mockKanban = ({ limits = {}, rules = {} }: KanbanOverride) => {
    const whole = (value: number | null | undefined, min: number, max: number) => value == null || (Number.isInteger(value) && value >= min && value <= max);
    const label = rules.fast_path_label;
    const ok =
      [limits.plan, limits.implement, limits.ci, limits.review_ship].every((v) => whole(v, 1, 100)) &&
      whole(rules.max_ci_bounces, 1, 20) &&
      whole(rules.return_overflow, 0, 10) &&
      whole(rules.review_reminder_hours, 1, 720) &&
      (label == null || (label.trim() !== "" && [...label].length <= 50));
    if (!ok) throw new ApiError("refused", "invalid_kanban");
  };
  snap = { ...snap, projectBoards: registry.map((p) => mockBoard(p.identity, {})) };
  // #2956: nobody starts, or puts input into, the worker of a task on hold, or of one that waits for room
  // after a hold.
  const awake = (is: (task: TaskRow) => boolean): void => {
    const row = (snap.tasks ?? []).find((t) => is(t) && (t.hold != null || t.waits_since != null));
    if (row) throw new ApiError("refused", row.hold ? "on_hold" : "waits_for_room");
  };
  // Whether IMPLEMENT of a project takes one more returned item: its limit and `return_overflow` (FR-014).
  // #2956: the row an order is about, and the dependents whose wait changes with it.
  const orderable = (task: string): TaskRow => {
    if (!isOwner) throw new ApiError("forbidden");
    return liveTask(task);
  };
  const liveTask = (task: string): TaskRow => {
    const row = (snap.tasks ?? []).find((t) => t.id === task);
    if (!row) throw new ApiError("refused", "not_found");
    if (ended(row)) throw new ApiError("refused", "task_finished");
    return row;
  };
  // `row` as its hold leaves it. What it waits for outside the board is shown still; room is no longer waited for.
  const onHold = ({ waits_since: _since, waiting, first: _first, ...rest }: TaskRow, forTask?: string): TaskRow => ({
    ...rest,
    ...(waiting && rest.phase !== "review_ship" && waiting.cause !== "phase" && waiting.cause !== "machine" ? { waiting } : {}),
    holds_slot: false,
    hold: { since: Math.floor(Date.now() / 1000), by: { kind: "user", name: "you" }, ...(forTask === undefined ? {} : { for_task: forTask }) },
  });
  const pushOrdered = (row: TaskRow, cause: "dependency" | "on_hold_dependency") => {
    const waits = (t: TaskRow) => t.after === row.id && (t.waiting?.cause === "dependency" || t.waiting?.cause === "on_hold_dependency");
    const dependents = (snap.tasks ?? []).filter(waits).map((t): TaskRow => ({ ...t, waiting: { cause } }));
    pushBatch([row, ...dependents].map((value) => ({ kind: "upsert" as const, entity: { type: "task" as const, value } })));
  };
  // The room a task lacks to run first, and who has it: the places of the phase it goes to and those over
  // all projects. A task whose row says which room it lacks, as a test pushed it, lacks that.
  const firstRoom = (row: TaskRow): Pick<FirstRoom, "full" | "takers"> => {
    const said = row.first?.lacks;
    if (said?.cause === "room") return { full: said.full, takers: said.takers };
    const to = row.phase === "todo" ? (row.fast_path ? "implement" : "plan") : row.phase;
    if (ended(row) || (row.holds_slot && row.phase !== "todo")) return { full: [], takers: [] };
    const others = (snap.tasks ?? []).filter((t) => t.id !== row.id && t.holds_slot && t.phase !== "todo" && !ended(t));
    const planned = (t: TaskRow) => t.phase === "plan" || t.phase === "implement";
    const every: { room: RoomKind; holders: TaskRow[]; limit: number }[] = [
      { room: { kind: "phase", project: row.project, phase: to as Phase }, holders: others.filter((t) => t.project === row.project && t.phase === to), limit: phaseLimit({ ...row, phase: to }) },
      ...(to === "plan" || to === "implement" ? [{ room: { kind: "all_projects" as const }, holders: others.filter(planned), limit: snap.projectBoards?.find((b) => b.project === row.project)?.global_cap ?? 8 }] : []),
    ];
    const kinds = every.filter((k) => k.holders.length >= k.limit);
    const waitsForPerson = new Set(["decision", "github_review", "github_rule", "merge_refused"]);
    const before = chainBefore(row);
    const takers = others
      .filter((t) => kinds.some((k) => k.holders.includes(t)))
      .map((t): Taker => ({
        task: t.id, title: t.title, project: t.project, coordinator: t.coordinator, phase: t.phase,
        ...(t.session != null && !t.parked && !t.blocks?.length ? { busy: true } : {}),
        ...(t.first ? { first: true } : {}),
        ...(t.blocks?.length || waitsForPerson.has(t.waiting?.cause ?? "") ? { needs_person: true } : {}),
        frees: kinds.flatMap((k, at) => (k.holders.includes(t) ? [at] : [])),
        pickable: !before.has(t.id),
      }));
    return { full: kinds.map((k) => ({ room: k.room, count: k.holders.length, limit: k.limit, short: k.holders.length + 1 - k.limit })), takers };
  };
  // The tasks `row` comes after, directly or by way of others.
  const chainBefore = (row: TaskRow): Set<string> => {
    const before = new Set<string>();
    for (let at = row.after; at != null && !before.has(at); at = (snap.tasks ?? []).find((t) => t.id === at)?.after) before.add(at);
    return before;
  };
  const firstLacks = (row: TaskRow, tasks: TaskRow[]): FirstLacks | undefined => {
    if (row.waiting?.cause === "dependency" || row.waiting?.cause === "on_hold_dependency") return { cause: "dependency", on_hold: tasks.find((t) => t.id === row.after)?.hold != null };
    if (row.blocks?.length) return { cause: "blocked" };
    if (row.phase === "todo" && snap.coordinators?.find((c) => c.id === row.coordinator)?.runtime.state !== "running") return { cause: "coordinator_stopped" };
    const room = firstRoom(row);
    return room.full.length > 0 ? { cause: "room", ...room } : undefined;
  };
  // Pushes the rows of `changed` and those whose place among the first tasks, or whose lack, is another now.
  const pushFirst = (changed: TaskRow[], order: string[]) => {
    const now = (snap.tasks ?? []).map((t) => changed.find((c) => c.id === t.id) ?? t);
    const rows = now.flatMap((t): TaskRow[] => {
      const place = order.indexOf(t.id) + 1;
      if (place === 0 || !t.first) return changed.includes(t) ? [t] : [];
      const { lacks: _was, ...first } = t.first;
      const lacks = firstLacks(t, now);
      const next: TaskRow = { ...t, first: { ...first, place, ...(lacks ? { lacks } : {}) } };
      return changed.includes(t) || t.first.place !== place || JSON.stringify(t.first.lacks) !== JSON.stringify(lacks) ? [next] : [];
    });
    pushBatch(rows.map((value) => ({ kind: "upsert" as const, entity: { type: "task" as const, value } })));
    return rows;
  };
  const firstOrder = (): string[] => (snap.tasks ?? []).filter((t) => t.first).sort((a, b) => a.first!.place - b.first!.place).map((t) => t.id);
  const phaseLimit = (row: TaskRow): number => {
    const board = snap.projectBoards?.find((b) => b.project === row.project) ?? mockBoard(row.project, {});
    return row.phase === "todo" || row.phase === "handoff" || ended(row) ? Infinity : board.limits[row.phase as Exclude<Phase, "todo" | "handoff">];
  };
  // For IMPLEMENT at the end of the line of its project: no rule here orders it.
  const phaseWait = (project: string, phase: Phase): TaskRow["waiting"] => {
    if (phase !== "implement") return { cause: "phase", phase };
    const before = (snap.tasks ?? []).filter((t) => t.project === project && t.waiting?.cause === "phase" && t.waiting.phase === phase);
    return { cause: "phase", phase, position: before.length + 1 };
  };
  const returnHasRoom = (project: string) => {
    const board = snap.projectBoards?.find((b) => b.project === project) ?? mockBoard(project, {});
    return (snap.tasks ?? []).filter((t) => t.project === project && t.phase === "implement" && t.holds_slot).length < board.limits.implement + board.rules.return_overflow;
  };
  // The pull requests that wait for a review on GitHub (`setReviewRequired`).
  const reviewRequired = new Set<string>();
  const taskPlans = new Map<string, TaskPlan>();
  const taskSteps = new Map<string, TaskSteps | Promise<TaskSteps>>();
  const projectFlows = new Map<string, MockProjectFlow>();
  const dropPlaced = (project: string) => {
    const at = placedAt.get(project);
    if (!at) return;
    placedAt.delete(project);
    const entry = registry.find((p) => p.identity === at.identity);
    if (!entry) return;
    entry.placements = entry.placements.filter((x) => !(x.daemon === at.daemon && x.path === at.path));
    if (entry.placements.length === 0 && storesNothing(entry)) registry = registry.filter((p) => p !== entry);
  };
  const registryCopy = () =>
    registry.map((p) => {
      const owner = p.identity.startsWith("remote:") ? p.identity.split("/")[1]?.toLowerCase() : undefined;
      const byOwner = tokenStore.filter((t) => owner !== undefined && t.owner?.toLowerCase() === owner);
      const mapped = p.token !== null && tokenStore.some((t) => t.id === p.token);
      const tokenChoice = mapped ? "mapped" : byOwner.length === 1 ? "by_owner" : byOwner.length > 1 ? "ambiguous" : "none";
      const jira = p.jira ? { connection: p.jira.connection ? { ...p.jira.connection } : null, baseUrl: p.jira.baseUrl } : null;
      return { ...p, tokenChoice, envAllowlist: [...p.envAllowlist], jira, placements: p.placements.map((x) => ({ ...x })), repositories: p.repositories.map((r) => ({ ...r })) } as RegistryProjectEntry;
    });
  const tokenValue = (value: string) => {
    if (value.trim() === "" || /\s/.test(value.trim())) throw new ApiError("invalid_token");
  };
  // Review comments per location, and the count that names the next comment's id.
  const reviews = new Map<LocationId, ReviewComment[]>();
  let reviewSeq = 0;
  // Reviewed working-tree files per location (#2061 M5e3): the mock's files never change, so a mark stays current.
  // A mark's key is its pull request's number and its path, `0` for the working tree.
  const marks = new Map<LocationId, Set<string>>();
  const reviewEntry = (location: LocationId): ReviewEntry => ({
    comments: (reviews.get(location) ?? []).map((c) => ({ ...c, quote: [...c.quote] })),
    sending: false,
    marks: [...(marks.get(location) ?? [])].sort().map((key): ReviewMark => {
      const [pr, path] = [Number(key.slice(0, key.indexOf(" "))), key.slice(key.indexOf(" ") + 1)];
      return pr ? { path, pr, current: true } : { path, current: true };
    }),
  });
  const sendDrafts = (location: LocationId, pr?: number) => reviews.set(location, (reviews.get(location) ?? []).map((c) => (c.status === "draft" && c.pr === pr ? { ...c, status: "sent" } : c)));
  let settingsFailure = false;
  let rateLimited = false;
  const withinRate = () => {
    if (!rateLimited) return;
    rateLimited = false;
    throw new ApiError("rate_limited", "session_rate");
  };
  let promptRefused = false;
  // Enrollment tokens and certificates (#1729 M3): fixture daemons hold a valid certificate until a test changes it.
  let isOwner = true;
  /** The suggestions marked (#3141), by `<kind>:<id>` of the project or coordinator. */
  const tokenMarks = new Map<string, MockMarks>();
  let enrollSerial = 0;
  let enrollTokens: EnrollmentToken[] = [];
  // Provisioned daemons (#1957): an in-memory list, a start that walks its steps on a timer, and the feed.
  let provisionerKinds: ProvisionerKind[] = [{ kind: "kubernetes", offered: true }];
  let provisionFailure: { step: ProvisionStep; cause: string; reason?: string } | null = null;
  let provisionSerial = 0;
  const provisioned = new Map<string, { row: ProvisionedSummary; settings: KindSettings; attempt: StartStep[]; failure?: ProvisionedSummary["failure"] }>();
  const provisionedSessions = new Map<string, string[]>();
  const provisionTimers = new Map<string, ReturnType<typeof setTimeout>>();
  const putProvisioned = (id: string, row: ProvisionedSummary) => {
    provisioned.get(id)!.row = row;
    pushBatch([{ kind: "upsert", entity: { type: "provisioned", value: { ...row } } }]);
  };
  const provisionedEntry = (id: string) => {
    const found = provisioned.get(id);
    if (!found) throw new ApiError("not_found");
    return found;
  };
  const stepProvisionStart = (id: string, index: number) => {
    const entry = provisioned.get(id);
    if (!entry) return;
    const step = PROVISION_STEPS[index]!;
    const { step: _, failure: __, ...rest } = entry.row;
    entry.attempt = [...entry.attempt.slice(0, index), { step, done: false, elapsedMs: 0 }];
    putProvisioned(id, { ...rest, state: "starting", desired: "running", step });
    const finishStep = () => {
      const e = provisioned.get(id);
      if (!e) return;
      if (provisionFailure?.step === step) {
        const failed = provisionFailure;
        provisionFailure = null;
        const failure = { step, cause: failed.cause, reason: failed.reason ?? failed.cause, elapsed_ms: MOCK_PROVISION_STEP_MS * (index + 1) };
        e.failure = failure;
        const { step: _s, ...row } = e.row;
        putProvisioned(id, { ...row, state: "failed", failure });
        return;
      }
      e.attempt[index] = { step, done: true, elapsedMs: MOCK_PROVISION_STEP_MS };
      if (index + 1 < PROVISION_STEPS.length) stepProvisionStart(id, index + 1);
      else {
        const { step: _s, ...row } = e.row;
        putProvisioned(id, { ...row, state: "running", desired: "running" });
        }
    };
    provisionTimers.set(id, setTimeout(finishStep, MOCK_PROVISION_STEP_MS));
  };
  const invalidSettings = (settings: KindSettings, name: string) => {
    const fields = [];
    if (!name.trim()) fields.push({ field: "name", reason: "empty" });
    if (!settings.image.trim()) fields.push({ field: "image", reason: "empty" });
    if (settings.cpu_milli <= 0) fields.push({ field: "cpu_milli", reason: "not_positive" });
    return fields;
  };
  const saveProvisioned = (name: string, settings: KindSettings, existing?: string): ProvisionSaveResult => {
    const fields = invalidSettings(settings, name);
    if (fields.length) return { outcome: "invalid_settings", fields };
    const taken = [...provisioned.values()].find((e) => e.row.name === name && e.row.id !== existing);
    if (taken) return { outcome: "name_in_use", existing: taken.row.id };
    if (existing) {
      const entry = provisionedEntry(existing);
      entry.settings = { ...settings };
      putProvisioned(existing, { ...entry.row });
      return { outcome: "saved", row: { ...entry.row } };
    }
    provisionSerial += 1;
    const id = `pv${provisionSerial}`;
    const row: ProvisionedSummary = { id, name, kind: settings.kind, desired: "stopped", state: "stopped" };
    provisioned.set(id, { row, settings: { ...settings }, attempt: [] });
    pushBatch([{ kind: "upsert", entity: { type: "provisioned", value: { ...row } } }]);
    return { outcome: "saved", row: { ...row } };
  };
  // The owner's user operations (#1733 M4): two fixture users and the signed-in owner's one identity; the rules are the orchestrator's.
  let inviteSerial = 0;
  const mockUsers = new Map<string, UserRole>([["owner", "owner"], ["u2", "viewer"]]);
  const mockIdentities = new Set<string>(["github:1"]);
  // What the users screen shows besides the role (#1953 FR-001); only the signed-in owner's own identity carries its subject.
  const mockUserInfo = new Map<string, { name: string; createdAt: number; identities: UserIdentity[] }>([
    ["owner", { name: "Owner", createdAt: MOCK_NOW - 86_400 * 30, identities: [{ provider: "github", email: "owner@example.com", verified: true, subject: "1" }] }],
    ["u2", { name: "Ada Lovelace", createdAt: MOCK_NOW - 86_400 * 3, identities: [{ provider: "google", email: "u2@example.com", verified: false }] }],
  ]);
  const ownersLeft = (without: string) => [...mockUsers].filter(([id, role]) => role === "owner" && id !== without).length;
  const daemonCerts = new Map<DaemonId, DaemonCert>(buildFixture().daemons.map((d) => [d.id, { state: "valid", expiresAt: MOCK_NOW + 86_400 }]));
  const planUsage = new Map<DaemonId, PlanUsage>();
  const startups = new Map<DaemonId, DaemonStartup>();
  const startupScripts = new Map<DaemonId, StartupScript>();
  // The daemon-wide environment allowlists (#2175, FR-045), by daemon; a daemon without an entry has an empty one.
  const daemonEnvAllowlists = new Map<DaemonId, string[]>();
  const startupScriptOf = (daemon: DaemonId): DaemonStartupScript => {
    const script = startupScripts.get(daemon);
    return script ? { editable: true, script: { ...script } } : { editable: true };
  };
  // The echo terminal: every session's output so far, and its open streams' listeners.
  const output = new Map<SessionId, Uint8Array[]>();
  const terminals = new Map<SessionId, Set<(e: TerminalEvent) => void>>();
  // Terminals held in `opening` by `control.holdTerminalOpen`; null when none is held.
  let heldOpens: { open(): void; refuse(): void }[] | null = null;
  const emit = (id: SessionId, e: TerminalEvent) => {
    for (const cb of [...(terminals.get(id) ?? [])]) cb(e);
  };
  const append = (id: SessionId, data: Uint8Array) => {
    const chunks = output.get(id) ?? [];
    const pos = chunks.reduce((n, c) => n + c.length, 0);
    output.set(id, [...chunks, data]);
    emit(id, { type: "output", epoch: 1, pos, data });
  };
  // The echo agent: each structured session's transcript, and its open transcripts' listeners.
  const transcripts = new Map<SessionId, ContentEntry[]>();
  const followers = new Map<SessionId, Set<(e: TranscriptEvent) => void>>();
  const transcriptOf = (id: SessionId) => transcripts.get(id) ?? mockContent(id);
  /** Pending permission prompts by session (#2061 M3c): a prompt that mentions "permission" asks one. */
  const prompts = new Map<SessionId, PermissionPrompt[]>();
  let confirmations: PendingConfirmation[] = [];
  let confirmationId = 0;
  const confirmationListeners = new Set<(items: PendingConfirmation[]) => void>();
  const answeredConfirmations: { id: number; allow: boolean }[] = [];
  const publishConfirmations = () => {
    for (const cb of [...confirmationListeners]) cb(confirmations);
  };
  let nextPrompt = 1;
  let nextAgent = 1;
  const addEntry = (id: SessionId, role: ContentEntry["role"], kind: ContentEntry["kind"], text: string, toolUseId?: string, parent?: string): ContentEntry => {
    const held = transcriptOf(id);
    const entry: ContentEntry = { seq: (held.at(-1)?.seq ?? 0) + 1, role, kind, text, ...(toolUseId ? { tool_use_id: toolUseId } : {}), ...(parent ? { parent_tool_use_id: parent } : {}) };
    transcripts.set(id, [...held, entry]);
    return entry;
  };
  /** Each session's turn, hold and queue (#3001), once a test set one or a turn runs. */
  const inputs = new Map<SessionId, SessionInputView>();
  let opens = 0;
  let stopsIgnored = false;
  let nextQueued = 1;
  /** The whole input of each prompt `askPermission` made. */
  const wholeInputs = new Map<number, string>();
  /** A waiting message and its session's input, or `queue_gone`. */
  const queuedOf = (id: SessionId, entry: number) => {
    const input = inputs.get(id);
    const found = input?.queue.find((q) => q.id === entry);
    if (!input || !found) throw new ApiError("refused", "queue_gone");
    return { input, found, without: { ...input, queue: input.queue.filter((q) => q.id !== entry) } };
  };
  /** A message the agent received, and its answer. */
  /** A user's message, naming the pictures sent with it (#3520). */
  const addSent = (id: SessionId, text: string, pictures: readonly { name: string }[] = []) => {
    const said = addEntry(id, "user", "text", text);
    if (pictures.length > 0) said.attachments = pictures.map((p) => p.name);
    return said;
  };
  const echoed = (id: SessionId, text: string, pictures?: readonly { name: string }[]) => [addSent(id, text, pictures), addEntry(id, "assistant", "text", `Echo: ${text}`)];
  /** Each session's reported command list and the event `seq` it came from (#2351); absent: none. */
  const commandLists = new Map<SessionId, { seq: number; list: SessionCommand[] }>();
  let commandsSeq = 0;
  const tell = (id: SessionId, e: TranscriptEvent) => {
    for (const cb of [...(followers.get(id) ?? [])]) cb(e);
  };
  /** Stops turn `turn`; what was handed over is received once it has ended. */
  const stop = (id: SessionId, turn: number) => {
    const input = inputs.get(id);
    if (input?.turn.phase !== "busy" || input.turn.turn !== turn) return;
    setInput(id, { ...input, turn: { ...input.turn, stop: "asked" } });
    if (stopsIgnored) return;
    queueMicrotask(() => {
      const now = inputs.get(id) ?? input;
      const end = addEntry(id, "system", "status", "");
      end.turn_end = true;
      end.interrupted = true;
      // The agent receives what was sent now after the turn that was stopped (#3218).
      tell(id, { type: "entries", entries: [end, ...(now.handed ?? []).flatMap((h) => echoed(id, h.text))] });
      setInput(id, { ...now, turn: { phase: "idle" }, hold: now.queue.length > 0, ...(now.handed ? { handed: [] } : {}) });
    });
  };
  const setInput = (id: SessionId, input: SessionInputView) => {
    inputs.set(id, input);
    tell(id, { type: "input", stream: 0, input });
  };
  /** The connection is gone: each open transcript hears it, as the real client tells it. */
  const lose = (s: ConnectionState) => {
    for (const id of [...followers.keys()]) tell(id, { type: "disconnected" });
    setConnection(s);
  };
  const echo = (data: Uint8Array) => new TextEncoder().encode(new TextDecoder().decode(data).replace(/\r/g, "\r\n"));

  const setConnection = (s: ConnectionState) => {
    connection = s;
    for (const cb of connListeners) cb(s);
  };
  const ended = (t: TaskRow) => t.phase === "done" || t.phase === "failed" || t.phase === "cancelled" || t.phase === "rejected";
  const listen = <T>(set: Set<T>, cb: T): Unsubscribe => {
    set.add(cb);
    return () => set.delete(cb);
  };
  // #3247: what holds per coordinator and per task. The mock links tasks by their issue only, not by
  // pull requests, and voids no "not required".
  const approvalOf = (at: Snapshot, coordinator: string, project: string): SettingInForce => {
    const own = at.coordinators?.find((c) => c.id === coordinator)?.settings?.approval.value;
    if (own) return { in_force: own, source: { level: "coordinator" } };
    const board = at.projectBoards?.find((b) => b.project === project);
    return board ? { in_force: board.require_approval ? "required" : "not_required", source: { level: "project", id: project } } : { in_force: "required", source: { level: "installation" } };
  };
  /** The owner's choices at tasks, in the order they were made. */
  let taskChoices = new Map<string, Approval>();
  const linked = (a: TaskRow, b: TaskRow) => a.id === b.id || (a.project === b.project && !!a.issue && a.issue.repository === b.issue?.repository && a.issue.number === b.issue?.number);
  const taskApproval = (at: Snapshot, t: TaskRow, choices: ReadonlyMap<string, Approval>): TaskSettingRow => {
    const base = approvalOf(at, t.coordinator, t.project);
    const from = [...choices].flatMap(([id, value]) => (value === "required" ? (at.tasks ?? []).filter((x) => x.id === id && linked(t, x)) : []))[0];
    const required: SettingInForce | undefined = from && { in_force: "required", source: from.id === t.id ? { level: "task" } : { level: "linked_task", id: from.id, name: from.title } };
    if (choices.get(t.id) === "not_required") return { choice: "not_required", in_force: "not_required", source: { level: "task" }, default: required ?? base };
    return required ? { choice: "required", ...required, default: base } : { ...base, default: base };
  };
  /** The choices after `value` at task `t`, and whether that lifts a "required" of linked tasks. */
  const choicesAfter = (t: TaskRow, value: Approval | null): { choices: Map<string, Approval>; changed: boolean; lift: boolean } => {
    const shown = taskApproval(snap, t, taskChoices).choice ?? null;
    const choices = new Map(taskChoices);
    if (shown === value) return { choices, changed: false, lift: false };
    const lift = value === null && shown === "required";
    if (value) {
      choices.delete(t.id);
      choices.set(t.id, value);
    } else if (lift) {
      for (const x of snap.tasks ?? []) if (linked(t, x) && choices.get(x.id) === "required") choices.delete(x.id);
    } else choices.delete(t.id);
    return { choices, changed: true, lift };
  };
  const coordinatorSettings = (at: Snapshot, c: CoordinatorView): CoordinatorSettingsRow => {
    const value = c.settings?.approval.value;
    const fixes = c.auto_fix !== false;
    return {
      approval: { ...(value ? { value } : {}), projects: c.projects.map((project) => ({ project, ...approvalOf(at, c.id, project) })) },
      auto_fix: { ...(fixes ? {} : { value: false }), projects: c.projects.map((project) => ({ project, in_force: fixes, source: { level: fixes ? "installation" : "coordinator" } })) },
    };
  };
  const overriding = (at: Snapshot, project: string): SettingCoordinator[] =>
    (at.coordinators ?? []).filter((c) => c.settings?.approval.value && c.projects.includes(project)).map(({ id, name }) => ({ id, name }));
  const differs = (a: unknown, b: unknown) => JSON.stringify(a) !== JSON.stringify(b);
  /** The rows whose derived settings are not what `at` holds. Without `all`, only those that have none, so a test's own values stay. */
  const derivedSettings = (at: Snapshot, all: boolean): ChangeInput[] => [
    ...(at.coordinators ?? []).flatMap((c): ChangeInput[] => {
      const settings = coordinatorSettings(at, c);
      return (all || !c.settings) && differs(c.settings, settings) ? [{ kind: "upsert", entity: { type: "coordinator", value: { ...c, settings } } }] : [];
    }),
    ...(at.tasks ?? []).flatMap((t): ChangeInput[] => {
      const settings = { approval: taskApproval(at, t, taskChoices) };
      return !ended(t) && (all || !t.settings) && differs(t.settings, settings) ? [{ kind: "upsert", entity: { type: "task", value: { ...t, settings } } }] : [];
    }),
    ...(at.projectBoards ?? []).flatMap((b): ChangeInput[] => {
      const approval = overriding(at, b.project);
      const { overridden_by: was, ...rest } = b;
      const value: ProjectBoard = approval.length ? { ...rest, overridden_by: { approval } } : rest;
      return (all || !was) && differs(was, value.overridden_by) ? [{ kind: "upsert", entity: { type: "project-board", value } }] : [];
    }),
  ];
  const sequenced = (inputs: ChangeInput[]) => inputs.map((c, i) => ({ ...c, seq: snap.seq + 1 + i }) as Change);
  snap = applyChanges(snap, sequenced(derivedSettings(snap, false)));
  /** `rederive` after a change of a value: every row follows it, as the orchestrator's do. */
  const pushBatch = (inputs: ChangeInput[], rederive = false) => {
    const given = sequenced(inputs);
    const derived = derivedSettings(applyChanges(snap, given), rederive);
    const batch = sequenced([...inputs, ...derived]);
    snap = applyChanges(snap, batch);
    log.push(...batch);
    for (const cb of feeds) cb(batch);
  };

  // #2778: repository changes and coordinators go through the feed, as the orchestrator's do.
  const repositoryProject = (project: string) => {
    if (!isOwner) throw new ApiError("forbidden");
    const entry = registry.find((p) => p.identity === project.trim());
    if (!entry) throw new ApiError("refused", "unknown_project");
    return entry;
  };
  const repositoriesChanged = (entry: RegistryProjectEntry) => {
    pushBatch([{ kind: "upsert", entity: { type: "project-repositories", value: { id: entry.identity, repositories: entry.repositories.map(repositoryToWire) } } }]);
    return registryCopy();
  };
  let coordinatorSerial = seeded.length;
  const mockSelection = (projects: string[]) => {
    const set = [...new Set(projects.map((p) => p.trim()))].sort();
    if (set.some((p) => p === "")) throw new ApiError("refused", "invalid_project");
    if (set.some((p) => !registry.some((r) => r.identity === p))) throw new ApiError("refused", "unknown_project");
    return set;
  };
  const coordinatorOf = (coordinator: string) => {
    const view = (snap.coordinators ?? []).find((c) => c.id === coordinator);
    if (!view) throw new ApiError("not_found");
    return view;
  };
  const sameSet = (a: string[] | undefined, b: string[]) => [...(a ?? [])].sort().join("\n") === [...b].sort().join("\n");
  // #3247: as the core's `approval::preview`.
  const approvalPreview = (change: ApprovalChange): ApprovalPreview => {
    const open = (snap.tasks ?? []).filter((t) => !ended(t));
    let after: Snapshot;
    let reached: string[];
    let addsToLoose = false;
    let choices = taskChoices;
    let lift = false;
    if (change.kind === "task") {
      const task = open.find((t) => t.id === change.task);
      const done = task && choicesAfter(task, change.value ?? null);
      if (!task || !done?.changed) return { projects: [], tasks: [], no_checks_green: [], needs_confirm: false };
      ({ choices, lift } = done);
      after = snap;
      reached = [task.project];
    } else if (change.kind === "coordinator") {
      const view = coordinatorOf(change.coordinator);
      const approval = { projects: [], ...(change.value ? { value: change.value } : {}) };
      after = { ...snap, coordinators: (snap.coordinators ?? []).map((c) => (c === view ? { ...c, settings: { ...coordinatorSettings(snap, c), approval } } : c)) };
      const theirs = [...view.projects, ...open.filter((t) => t.coordinator === view.id).map((t) => t.project)];
      reached = theirs.filter((p) => approvalOf(snap, view.id, p).in_force !== approvalOf(after, view.id, p).in_force);
    } else if (change.kind === "projects") {
      const view = coordinatorOf(change.coordinator);
      after = snap;
      reached = change.projects.filter((p) => !view.projects.includes(p));
      addsToLoose = view.settings?.approval.value === "not_required" && reached.length > 0;
    } else {
      after = { ...snap, projectBoards: (snap.projectBoards ?? []).map((b) => (b.project === change.project ? { ...b, require_approval: change.required } : b)) };
      reached = (snap.projectBoards ?? []).some((b) => b.project === change.project && b.require_approval !== change.required) ? [change.project] : [];
    }
    const loosens = (coordinator: string, project: string) => approvalOf(snap, coordinator, project).in_force === "required" && approvalOf(after, coordinator, project).in_force === "not_required";
    const loosened = open.filter((t) => taskApproval(snap, t, taskChoices).in_force === "required" && taskApproval(after, t, choices).in_force === "not_required");
    const projects = [...new Set(reached)].sort();
    return {
      projects,
      tasks: loosened.filter((t) => lift || t.phase === "review_ship").map((t) => t.id).sort(),
      no_checks_green: projects.filter((p) => snap.projectBoards?.find((b) => b.project === p)?.rules.no_checks_green),
      needs_confirm: lift || addsToLoose || loosened.length > 0 || (change.kind === "coordinator" && projects.some((p) => loosens(change.coordinator, p))),
      ...(lift ? { lift } : {}),
    };
  };
  /** The answer in place of a save whose confirmation is missing or names something else. */
  const unconfirmed = (change: ApprovalChange, confirm: ApprovalConfirmation | undefined): { outcome: "confirmation_outdated"; preview: ApprovalPreview } | null => {
    const preview = approvalPreview(change);
    const named = confirm && sameSet(confirm.projects, preview.projects) && (!preview.lift || sameSet(confirm.tasks, preview.tasks));
    return preview.needs_confirm && !named ? { outcome: "confirmation_outdated", preview } : null;
  };
  const ownerOnly = () => {
    if (role !== "owner") throw new ApiError("refused", "owner_only");
  };
  const rowOf = ({ runtime: _runtime, ...row }: CoordinatorView): CoordinatorRow => structuredClone(row);
  // What a worker with a pod of its own would lose, as the feed last said (#2915).
  const lossOf = (child: ChildRow): WorkerLoss => {
    const away = child.pod?.state === "unreachable";
    const unsaved = child.pod?.unsaved ?? (away ? { read: "unknown", why: "offline", repositories: [] } : { read: "read", repositories: [] });
    return { unit: child.unit, project: child.project, branch: `task-${child.unit}`, in_turn: false, digest: JSON.stringify(unsaved), unsaved };
  };
  const keptChild = (unit: string, states: readonly string[] = ["kept"]): ChildRow => {
    const child = (snap.children ?? []).find((c) => c.unit === unit);
    if (!child?.pod || !states.includes(child.pod.state)) throw new ApiError("refused", "not_kept");
    return child;
  };
  let startedSerial = 0;
  /** A structured session with a place of its own, on what it was resolved to (#2992): `model` and `effort` stay with it. */
  const startedSession = (coordinator: CoordinatorView, name: string, runsOn: { model?: string | null; effort?: string | null }): { id: SessionId; changes: ChangeInput[] } => {
    const n = ++startedSerial;
    const daemon = (snap.daemons.find((d) => d.status === "online") ?? snap.daemons[0])?.id;
    if (!daemon) throw new ApiError("refused", "no_capacity");
    const [project, location, id] = [toProjectId(`area-${n}`), toLocationId(`area-${n}-l1`), toSessionId(`area-${n}-s1`)];
    const session: Session = { id, locationId: location, name, kind: "structured", state: "idle", provider: "claude_code", ...(runsOn.model ? { model: runsOn.model } : {}), ...(runsOn.effort ? { effort: runsOn.effort } : {}) };
    return {
      id,
      changes: [
        { kind: "upsert", entity: { type: "project", value: { id: project, daemonId: daemon, name, coordinator: coordinator.id } } },
        { kind: "upsert", entity: { type: "location", value: { id: location, projectId: project, name, branch: "main", isDefault: true } } },
        { kind: "upsert", entity: { type: "session", value: session } },
      ],
    };
  };
  /** Starts a coordinator that is not running, as `start_in_area`: its own model, else Settings' (`default-models.json`). */
  const startCoordinator = (coordinator: string) => {
    if (!isOwner) throw new ApiError("forbidden");
    const view = coordinatorOf(coordinator);
    if (view.runtime.state === "running" && view.runtime.session) return;
    const { id, changes } = startedSession(view, view.name, { model: view.choices?.model ?? snap.defaultModels?.coordinator, effort: view.choices?.effort });
    pushBatch([...changes, { kind: "upsert", entity: { type: "coordinator", value: { ...view, runtime: { attempts: view.runtime.attempts, state: "running", session: id } } } }]);
  };

  const api: Api = {
    orchestrator: {
      getSnapshot: async () => JSON.parse(JSON.stringify(snap)) as Snapshot,
      subscribe(sinceSeq, onBatch) {
        const missed = log.filter((c) => c.seq > sinceSeq);
        if (missed.length) onBatch(missed);
        return listen(feeds, onBatch);
      },
      onSnapshot: () => () => undefined,
      readSession: async (ref, options) => (snap.sessions.some((s) => s.id === ref.session) ? shownContent(transcriptOf(ref.session), options?.raw === true).map(([, e]) => e) : []),
      retry: () => setConnection({ kind: "connected" }),
      listProviders: async () => ["claude_code", "codex"],
      async createSession(where, kind, options) {
        created += 1;
        const id = toSessionId(`new-${created}`);
        const name = kind === "terminal" ? `terminal ${created}` : `${kind.provider} ${created}`;
        pushBatch([{ kind: "upsert", entity: { type: "session", value: { id, locationId: where.location, name, kind: kind !== "terminal" && kind.provider === "claude_code" && options?.structured !== false ? "structured" : "terminal", state: "idle", ...(kind !== "terminal" && options?.structured !== false ? { provider: kind.provider } : {}), ...(options?.model ? { model: options.model } : {}), ...(options?.permissionMode ? { permissionMode: options.permissionMode } : {}) } } }]);
        // As the daemon: a structured session gets its first prompt as its first user message, once
        // (ws_prompt_prefill `a_created_sessions_prompt_reaches_its_cli`; 2198 M4).
        if (kind !== "terminal" && options?.prompt?.trim()) addEntry(id, "user", "text", options.prompt);
        return id;
      },
      async endSession(ref) {
        emit(ref.session, { type: "ended", exitStatus: 0 });
        terminals.delete(ref.session);
        output.delete(ref.session);
        tell(ref.session, { type: "closed" });
        followers.delete(ref.session);
        transcripts.delete(ref.session);
        if (snap.sessions.some((s) => s.id === ref.session)) pushBatch([{ kind: "remove", entity: { type: "session", id: ref.session } }]);
      },
      // The mock has no credential relay (#2630), so a restart with refresh binds nothing: a session of a
      // project with upstreams mapped comes back with the relay-unavailable notice naming them, one
      // without comes back with no notice, as the daemon reports a fully bound start.
      async restartSession(ref) {
        awake((t) => t.session === ref.session);
        const found = snap.sessions.find((x) => x.id === ref.session);
        if (!found) return;
        const project = snap.locations.find((l) => l.id === found.locationId)?.projectId;
        // A fixture project carries no identity; the mock treats it as the registry's one seeded project.
        const identity = project === undefined ? undefined : (placedAt.get(project)?.identity ?? snap.projects.find((p) => p.id === project)?.identity ?? SEEDED_IDENTITY);
        const upstreams = identity === undefined ? [] : upstreamStore.filter((u) => u.mappedProjects.includes(identity)).map((u) => u.name);
        const { bindingNotice: _previous, ...rest } = found;
        pushBatch([{ kind: "upsert", entity: { type: "session", value: upstreams.length > 0 ? { ...rest, bindingNotice: { kind: "relay_unavailable", upstreams } } : rest } }]);
      },
      async dismissLostToOom(ref) {
        const found = snap.sessions.find((s) => s.id === ref.session);
        if (!found) return;
        const { lostToOom: _lost, ...rest } = found;
        pushBatch([{ kind: "upsert", entity: { type: "session", value: rest } }]);
      },
      async renameSession(ref, name) {
        const found = snap.sessions.find((s) => s.id === ref.session);
        if (!found) return;
        const { displayName: _old, ...rest } = found;
        const value = name ? { ...rest, displayName: name } : rest;
        pushBatch([{ kind: "upsert", entity: { type: "session", value } }]);
      },
      openTerminal(ref, from) {
        const listeners = new Set<(e: TerminalEvent) => void>();
        const stream = (e: TerminalEvent) => {
          for (const cb of [...listeners]) cb(e);
        };
        terminals.set(ref.session, new Set([stream]));
        let closed = false;
        const begin = () => {
          if (closed) return;
          const startAt = from?.epoch === 1 ? from.pos : 0;
          stream({ type: "opened", epoch: 1, start: 0, pos: startAt });
          let pos = 0;
          for (const data of output.get(ref.session) ?? []) {
            if (pos + data.length > startAt) stream({ type: "output", epoch: 1, pos: Math.max(pos, startAt), data: data.subarray(Math.max(0, startAt - pos)) });
            pos += data.length;
          }
        };
        if (heldOpens) heldOpens.push({ open: begin, refuse: () => !closed && stream({ type: "refused", reason: "not_found" }) });
        else queueMicrotask(begin);
        return {
          write: (data) => append(ref.session, echo(data)),
          resize: () => undefined,
          close: () => {
            closed = true;
            if (terminals.get(ref.session)?.has(stream)) terminals.delete(ref.session);
          },
          onOutput: (cb) => listen(listeners, cb),
        };
      },
      openTranscript(ref, options) {
        const raw = options?.raw === true;
        const stream = ++opens;
        const listeners = new Set<(e: TranscriptEvent) => void>();
        const deliver = (e: TranscriptEvent) => {
          for (const cb of [...listeners]) cb(e);
        };
        // Live entries as this transcript numbers them; ones it does not show are dropped.
        const follower = (e: TranscriptEvent) => {
          if (e.type === "input") return deliver({ ...e, stream });
          if (e.type !== "entries") return deliver(e);
          const shown = new Map(shownContent(transcriptOf(ref.session), raw));
          const entries = e.entries.flatMap((x) => shown.get(x.seq) ?? []);
          if (entries.length) deliver({ type: "entries", entries });
        };
        followers.set(ref.session, new Set([...(followers.get(ref.session) ?? []), follower]));
        const commandsOf = (id: SessionId) => {
          const held = commandLists.get(id);
          return held ? { commands: held.list, commandsSeq: held.seq } : {};
        };
        queueMicrotask(() => {
          if (!snap.sessions.some((s) => s.id === ref.session)) follower({ type: "refused", code: "not_found" });
          else follower({ ...commandsOf(ref.session), type: "opened", ...windowOf(shownContent(transcriptOf(ref.session), raw).map(([, e]) => e), options), prompts: prompts.get(ref.session) ?? [], stream, ...(inputs.has(ref.session) ? { input: inputs.get(ref.session)! } : {}) });
        });
        return {
          close: () => followers.get(ref.session)?.delete(follower),
          onEvent: (cb) => listen(listeners, cb),
        };
      },
      async getProjectSetup(_daemon, project) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("refused", "not_found");
        return setupCommands.get(project) ?? null;
      },
      async setProjectSetup(_daemon, project, command) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("refused", "not_found");
        const text = command?.trim() ?? "";
        if (text) setupCommands.set(project, text);
        else setupCommands.delete(project);
        return setupCommands.get(project) ?? null;
      },
      async runSetup(where) {
        if (!snap.locations.some((l) => l.id === where.location)) throw new ApiError("refused", "not_found");
        const command = setupCommands.get(where.project);
        if (!command) throw new ApiError("refused", "invalid_input");
        if (setupRuns.get(where.location)?.run.state === "running") throw new ApiError("refused", "busy");
        const run: SetupRun = { id: nextSetupRun++, command, state: "running", startedAt: 1_700_000_000, outputLines: 1 };
        setupRuns.set(where.location, { run, lines: [`$ ${command}`] });
        queueMicrotask(() => {
          setupTell(where.location, { type: "changed", run: { ...run } });
          setupTell(where.location, { type: "output", run: run.id, firstLine: 0, lines: [`$ ${command}`], dropped: 0 });
          if (/sleep/.test(command)) return;
          if (/fail/.test(command)) setupEnd(where.location, "failed", "Exited with status 1.");
          else setupEnd(where.location, "succeeded", "Exited with status 0.");
        });
      },
      async stopSetup(where) {
        if (setupRuns.get(where.location)?.run.state !== "running") throw new ApiError("refused", "not_found");
        queueMicrotask(() => setupEnd(where.location, "stopped", "Stopped."));
      },
      openSetup(where) {
        const listeners = new Set<(e: SetupEvent) => void>();
        const follower = (e: SetupEvent) => {
          for (const cb of [...listeners]) cb(e);
        };
        setupFollowers.set(where.location, new Set([...(setupFollowers.get(where.location) ?? []), follower]));
        queueMicrotask(() => {
          if (!snap.locations.some((l) => l.id === where.location)) {
            follower({ type: "refused", code: "not_found" });
            return;
          }
          const held = setupRuns.get(where.location);
          follower({ type: "opened", run: held ? { ...held.run } : null, firstLine: 0, lines: held ? [...held.lines] : [], dropped: 0 });
        });
        return {
          close: () => setupFollowers.get(where.location)?.delete(follower),
          onEvent: (cb) => listen(listeners, cb),
        };
      },
      async sendPrompt(ref, text, images) {
        awake((t) => t.session === ref.session);
        if (promptRefused) {
          promptRefused = false;
          throw new ApiError("refused", "mock");
        }
        const input = inputs.get(ref.session);
        if (input?.turn.phase === "busy") {
          const pictures = (images ?? []).map((i) => ({ name: i.name, size: Math.floor((i.data.length * 3) / 4) }));
          setInput(ref.session, { ...input, queue: [...input.queue, { id: 1000 + nextQueued++, text, pictures }] });
          return;
        }
        const said = addSent(ref.session, text, images ?? []);
        if (/subagent permission/i.test(text)) {
          // "subagent permission" (#2296 FR-007): a subagent's own Bash call asks for permission while
          // its run is folded, so the prompt must show under the folded group line.
          const agent = `toolu_mock_agent_${nextAgent++}`;
          const id = nextPrompt++;
          const toolUseId = `toolu_mock_${id}`;
          const entries = [
            said,
            addEntry(ref.session, "assistant", "tool_call", 'Task {"subagent_type":"Explore","description":"Run the tests","prompt":"Run the tests."}', agent),
            addEntry(ref.session, "assistant", "text", "Running the tests.", undefined, agent),
            addEntry(ref.session, "assistant", "tool_call", 'Bash {"command":"npm test"}', toolUseId, agent),
          ];
          const prompt: PermissionPrompt = { id, tool_use_id: toolUseId, tool_name: "Bash", input_preview: '{"command":"npm test"}', ask: { kind: "tool" }, always_allow: 'Bash: "npm test"' };
          prompts.set(ref.session, [...(prompts.get(ref.session) ?? []), prompt]);
          queueMicrotask(() => {
            tell(ref.session, { type: "entries", entries });
            tell(ref.session, { type: "permission_requested", prompt });
          });
          return;
        }
        if (/permission/i.test(text)) {
          const id = nextPrompt++;
          const toolUseId = `toolu_mock_${id}`;
          const call = addEntry(ref.session, "assistant", "tool_call", 'Bash {"command":"npm test"}', toolUseId);
          const prompt: PermissionPrompt = { id, tool_use_id: toolUseId, tool_name: "Bash", input_preview: '{"command":"npm test"}', ask: { kind: "tool" }, always_allow: 'Bash: "npm test"' };
          prompts.set(ref.session, [...(prompts.get(ref.session) ?? []), prompt]);
          queueMicrotask(() => {
            tell(ref.session, { type: "entries", entries: [said, call] });
            tell(ref.session, { type: "permission_requested", prompt });
          });
          return;
        }
        // 2198 M4 (FR-010) triggers, checked before "subagent":
        // - "CLI crash": a subagent starts, then the CLI exits mid-turn: a `cli_exited` turn outcome and
        //   no `result`, as the daemon writes a `TurnEndedWithoutResult` note.
        // - "background subagent": a background run (`run_in_background`) whose launch is answered at
        //   once, the turn ends, and the run reports finished 1.5 s later with a second result, as the
        //   daemon turns the CLI's `task_notification` into one; nothing once the session ended.
        if (/\bCLI crash\b/i.test(text)) {
          const id = `toolu_mock_agent_${nextAgent++}`;
          const call = addEntry(ref.session, "assistant", "tool_call", 'Task {"subagent_type":"general-purpose","description":"Run the checks","prompt":"Run the checks."}', id);
          const step = addEntry(ref.session, "assistant", "text", "Running the checks.", undefined, id);
          const exited = addEntry(ref.session, "system", "status", "");
          exited.turn_end = true;
          exited.cli_exited = true;
          queueMicrotask(() => tell(ref.session, { type: "entries", entries: [said, call, step, exited] }));
          return;
        }
        const run: ContentEntry[] = [];
        // #2232 US1 triggers (FR-001, FR-002):
        // - "refused background": a background call the agent answers with an error result
        //   (`is_error`), as a refused call is; the turn ends.
        // - "idle exit": a background run launches, the turn ends, then the CLI exits while idle: the
        //   daemon's `TurnEndedWithoutResult` note, a `cli_exited` outcome, 1 s later.
        // - "long background subagent": a background run that never reports finished.
        if (/refused background/i.test(text)) {
          const id = `toolu_mock_agent_${nextAgent++}`;
          run.push(addEntry(ref.session, "assistant", "tool_call", 'Task {"subagent_type":"general-purpose","description":"Deploy","prompt":"Deploy.","run_in_background":true}', id));
          const refused = addEntry(ref.session, "system", "tool_result", "Permission to use Task was denied.", id);
          refused.is_error = true;
          run.push(refused);
        } else if (/idle exit|long background subagent/i.test(text)) {
          const id = `toolu_mock_agent_${nextAgent++}`;
          run.push(
            addEntry(ref.session, "assistant", "tool_call", 'Task {"subagent_type":"general-purpose","description":"Watch the logs","prompt":"Watch the logs.","run_in_background":true}', id),
            addEntry(ref.session, "system", "tool_result", "Async agent launched successfully.", id),
          );
          if (/idle exit/i.test(text))
            setTimeout(() => {
              if (!snap.sessions.some((s) => s.id === ref.session)) return;
              const exited = addEntry(ref.session, "system", "status", "");
              exited.turn_end = true;
              exited.cli_exited = true;
              tell(ref.session, { type: "entries", entries: [exited] });
            }, 1000);
        } else if (/background subagent/i.test(text)) {
          const id = `toolu_mock_agent_${nextAgent++}`;
          run.push(
            addEntry(ref.session, "assistant", "tool_call", 'Task {"subagent_type":"general-purpose","description":"Watch the build","prompt":"Watch the build.","run_in_background":true}', id),
            addEntry(ref.session, "system", "tool_result", "Async agent launched successfully.", id),
          );
          setTimeout(() => {
            if (!snap.sessions.some((s) => s.id === ref.session)) return;
            const note = addEntry(ref.session, "assistant", "text", "The build passed.", undefined, id);
            const finished = addEntry(ref.session, "system", "tool_result", "The build passed.", id);
            tell(ref.session, { type: "entries", entries: [note, finished] });
          }, 1500);
        } else if (/subagent/i.test(text)) {
          // "subagent" runs an Explore subagent first, its entries under its call (#2061 T268).
          const id = `toolu_mock_agent_${nextAgent++}`;
          const read = `${id}_read`;
          run.push(
            addEntry(ref.session, "assistant", "tool_call", 'Task {"subagent_type":"Explore","description":"Find the tests","prompt":"List the test files."}', id),
            addEntry(ref.session, "assistant", "text", "Looking for the tests.", undefined, id),
            addEntry(ref.session, "assistant", "tool_call", 'Glob {"pattern":"**/*.test.ts"}', read, id),
            addEntry(ref.session, "system", "tool_result", "src/app.test.ts", read, id),
            addEntry(ref.session, "system", "tool_result", "One test file: src/app.test.ts.", id),
          );
        }
        const echo = addEntry(ref.session, "assistant", "text", `Echo: ${text}`);
        const done = addEntry(ref.session, "system", "status", "Done.");
        done.usage = { input_tokens: 1200, output_tokens: 300, cost_usd: 0.0125 };
        done.turn_end = true;
        queueMicrotask(() => tell(ref.session, { type: "entries", entries: [said, ...run, echo, done] }));
        // "attention" asks for the user a moment later, as an agent that stops on a question does (#2061 M3d).
        if (/attention/i.test(text)) {
          setTimeout(() => {
            const found = snap.sessions.find((s) => s.id === ref.session);
            if (found) pushBatch([{ kind: "upsert", entity: { type: "session", value: { ...found, state: "waiting", attention: true } } }]);
          }, 1500);
        }
      },
      async stopTurn(ref, turn) {
        stop(ref.session, turn);
      },
      async stopSession(ref) {
        const { queue: waiting = [], handed } = inputs.get(ref.session) ?? {};
        // What was sent now and not received waits again, marked (#3218).
        const queue = [...(handed ?? []).map(({ when: _, ...h }) => ({ ...h, unsure: true })), ...waiting];
        setInput(ref.session, { turn: { phase: "not_running" }, hold: queue.length > 0, queue, ...(handed ? { handed: [] } : {}) });
      },
      async editQueued(ref, entry, edit) {
        const { input, found } = queuedOf(ref.session, entry);
        if (found.pictures.length !== edit.pictures) throw new ApiError("refused", "queue_pictures_changed");
        const { unsure: _, ...rest } = found;
        const changed = { ...rest, text: edit.text, pictures: found.pictures.filter((_, i) => edit.keep.includes(i)) };
        setInput(ref.session, { ...input, queue: input.queue.map((q) => (q.id === entry ? changed : q)) });
      },
      async removeQueued(ref, entry) {
        setInput(ref.session, queuedOf(ref.session, entry).without);
      },
      async takeQueued(ref, entry) {
        const { found, without } = queuedOf(ref.session, entry);
        setInput(ref.session, without);
        // A one-pixel picture under each name: the mock keeps no bytes.
        return { text: found.text, images: found.pictures.map((p) => ({ name: p.name, data: MOCK_PIXEL })) };
      },
      async releaseQueue(ref) {
        const input = inputs.get(ref.session);
        if (!input?.hold) return;
        const said = input.queue.flatMap((q) => echoed(ref.session, q.text, q.pictures));
        setInput(ref.session, { ...input, hold: false, queue: [] });
        tell(ref.session, { type: "entries", entries: said });
      },
      async sendNow(ref, entries) {
        const input = inputs.get(ref.session);
        if (!input?.handed) throw new ApiError("refused", "send_now_outdated");
        if (input.turn.phase === "not_running") throw new ApiError("refused", "session_not_running");
        const { queue, handed } = input;
        const busy = input.turn.phase === "busy";
        const named = queue.filter((q) => entries.includes(q.id));
        const goes = named.filter((q) => !busy || !q.between_turns);
        if (goes.length === 0) {
          if (handed.some((h) => entries.includes(h.id))) return;
          throw new ApiError("refused", named.length > 0 ? "needs_turn_end" : "queue_gone");
        }
        const left = queue.filter((q) => !goes.includes(q));
        // With no turn open they start one, which the mock ends at once.
        const now = busy ? goes.map(({ between_turns: _, unsure: __, ...q }) => ({ ...q, when: "next_pause" as const })) : [];
        const said = busy ? [] : goes.flatMap((q) => echoed(ref.session, q.text));
        setInput(ref.session, { ...input, hold: input.hold && left.length > 0, queue: left, handed: [...handed, ...now] });
        if (said.length > 0) tell(ref.session, { type: "entries", entries: said });
      },
      async interruptAndSend(ref, turn, entry) {
        const input = inputs.get(ref.session);
        if (!input?.handed || !input.interrupt_and_send) throw new ApiError("refused", "send_now_outdated");
        if (input.turn.phase === "not_running") throw new ApiError("refused", "session_not_running");
        if (input.turn.phase !== "busy" || input.turn.turn !== turn) throw new ApiError("refused", "turn_ended");
        const { queue, handed } = input;
        const waiting = queue.find((q) => q.id === entry);
        const sent = handed.find((h) => h.id === entry);
        if (!waiting && !sent) throw new ApiError("refused", "queue_gone");
        // Its own turn is open and it is not yet received: there is nothing to interrupt for it.
        if (sent?.when === "next") return;
        const left = queue.filter((q) => q.id !== entry);
        let goes = handed;
        if (waiting) {
          const { between_turns: _, unsure: __, ...message } = waiting;
          goes = [...handed, { ...message, when: "next_pause" }];
        }
        setInput(ref.session, { ...input, hold: left.length > 0, queue: left, handed: goes });
        if (input.turn.stop === "none") stop(ref.session, turn);
      },
      async readPermissionInput(ref, id) {
        const prompt = (prompts.get(ref.session) ?? []).find((p) => p.id === id);
        if (!prompt) throw new ApiError("refused", "prompt_closed");
        return wholeInputs.get(id) ?? prompt.input_preview;
      },
      onConfirmations(cb) {
        confirmationListeners.add(cb);
        if (confirmations.length) cb(confirmations);
        return () => confirmationListeners.delete(cb);
      },
      async answerConfirmation(_daemon, id, allow) {
        if (!confirmations.some((c) => c.id === id)) throw new ApiError("refused", "not_pending");
        answeredConfirmations.push({ id, allow });
        confirmations = confirmations.filter((c) => c.id !== id);
        publishConfirmations();
      },
      async answerPermission(ref, id, choice) {
        awake((t) => t.session === ref.session);
        const pending = prompts.get(ref.session) ?? [];
        if (!pending.some((p) => p.id === id)) throw new ApiError("refused", "not_pending");
        prompts.set(
          ref.session,
          pending.filter((p) => p.id !== id),
        );
        const allowed = choice.kind === "allow" || choice.kind === "always_allow";
        const reply = addEntry(ref.session, "assistant", "text", allowed ? "Tests passed." : "Understood, I will not run it.");
        queueMicrotask(() => {
          tell(ref.session, { type: "permission_resolved", prompt: id, resolution: choice.kind === "always_allow" ? "allowed_always" : allowed ? "allowed" : "denied" });
          tell(ref.session, { type: "entries", entries: [reply] });
        });
      },
      async setPermissionMode(ref, mode) {
        const found = snap.sessions.find((s) => s.id === ref.session);
        if (!found) return;
        const { autoUnavailable: _fallback, ...rest } = found;
        pushBatch([{ kind: "upsert", entity: { type: "session", value: { ...rest, permissionMode: mode } } }]);
      },
      async setEffort(ref, effort) {
        const found = snap.sessions.find((s) => s.id === ref.session);
        if (!found) return;
        const { effort: _old, ...rest } = found;
        const value = effort ? { ...rest, effort } : rest;
        pushBatch([{ kind: "upsert", entity: { type: "session", value } }]);
      },
      async setModel(ref, model) {
        const found = snap.sessions.find((s) => s.id === ref.session);
        if (!found) return;
        // As the agent: a name it does not know is refused with its reason, the row keeps its model, and the
        // transcript gets the refusal's marker (#1737).
        if (model === "refuse-me") {
          const reason = `Model '${model}' not found`;
          const entry = { ...addEntry(ref.session, "system", "model_refused", reason), model };
          transcripts.set(ref.session, [...transcriptOf(ref.session).slice(0, -1), entry]);
          tell(ref.session, { type: "entries", entries: [entry] });
          throw new ApiError("refused", "model_refused");
        }
        const { model: _old, ...rest } = found;
        const value = model ? { ...rest, model } : rest;
        pushBatch([{ kind: "upsert", entity: { type: "session", value } }]);
        tell(ref.session, { type: "entries", entries: [addEntry(ref.session, "system", "model_changed", model ?? "default")] });
      },
      // The mock has no daemon to tell: a window's report changes nothing (#2061 M5g1).
      async reportView() {},
      // Projects and worktrees (#2061 M4b). A path must be absolute with no `..`; one with a
      // `not-a-repo` part is not a git repository.
      async addProjectByUrl(daemon, url) {
        withinRate();
        const match = /^(?:https:\/\/github\.com\/|git@github\.com:)([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/i.exec(url.trim());
        if (!match) throw new ApiError("refused", "invalid_url");
        const [owner = "", name = ""] = [match[1], match[2]].map((part) => part?.toLowerCase());
        const id = toProjectId(`${daemon}:remote:github.com/${owner}/${name}`);
        const existing = snap.projects.find((p) => p.id === id);
        if (existing && !existing.clone) return id;
        // A repository named `no-access` fails at once, as GitHub would for a private one.
        const repo = `${owner}/${name}`;
        const clone: ProjectClone = name.includes("no-access") ? { state: "failed", repo, reason: "not_found_or_no_access" } : { state: "cloning", repo };
        const identity = `remote:github.com/${owner}/${name}`;
        ensurePlaced(id, identity, daemon, `/clones/${owner}/${name}`);
        pushBatch([{ kind: "upsert", entity: { type: "project", value: { id, daemonId: daemon, name, clone, identity } } }]);
        return id;
      },
      async addProject(daemon, path) {
        if (!path.startsWith("/") || path.split("/").includes("..")) throw new ApiError("refused", "invalid_path");
        const name = path.split("/").filter(Boolean).at(-1);
        if (!name || path.includes("not-a-repo")) throw new ApiError("refused", "not_a_repository");
        added += 1;
        const id = toProjectId(`${daemon}-added-${added}`);
        const identity = `local:${path}`;
        ensurePlaced(id, identity, daemon, path);
        pushBatch([
          { kind: "upsert", entity: { type: "project", value: { id, daemonId: daemon, name, identity } } },
          { kind: "upsert", entity: { type: "location", value: { id: toLocationId(`${id}-root`), projectId: id, name, branch: "main", isDefault: true } } },
        ]);
      },
      // Daemon connections (#2061 M5g3a). A fixture daemon is a linked kubernetes daemon; a test turns one
      // offline with `pushChange` before it can be forgotten.
      async listDaemonDetails() {
        return snap.daemons.map((d) => ({ id: d.id, name: d.name, status: d.status, kind: "kubernetes", protocolVersion: MOCK_PROTOCOL_VERSION, lastSeen: MOCK_LAST_SEEN, capabilities: [CLAUDE_STATE_CAPABILITY], ...(daemonCerts.has(d.id) ? { cert: { ...daemonCerts.get(d.id)! } } : {}), ...(envNotices.get(d.id)?.length ? { envNotice: [...(envNotices.get(d.id) ?? [])] } : {}), ...(memories.has(d.id) ? { memory: { ...memories.get(d.id)! } } : {}), ...(claudeStates.has(d.id) ? { claudeState: { ...claudeStates.get(d.id)! } } : {}) }));
      },
      // Enrollment (#1729 FR-019): the Owner's tokens, kept in memory with their secrets dropped.
      async createEnrollmentToken(request = {}) {
        if (!isOwner) throw new ApiError("forbidden");
        withinRate();
        const ttl = request.ttlSeconds ?? 3600;
        if (ttl < 300 || ttl > 86_400) throw new ApiError("refused", "ttl_out_of_range");
        enrollSerial += 1;
        const tokenId = `tok${enrollSerial}`;
        const token = `mce_mock${enrollSerial}`;
        const expiresAt = MOCK_NOW + ttl;
        enrollTokens = [{ tokenId, state: "pending", createdBy: "client:owner", createdAt: MOCK_NOW, expiresAt, ...(request.label ? { label: request.label } : {}) }, ...enrollTokens];
        const enrollUrl = `${MOCK_ENROLL_BASE}/v1/enroll`;
        return {
          tokenId,
          token,
          expiresAt,
          url: MOCK_ENROLL_BASE,
          enrollUrl,
          caSha256: MOCK_CA_SHA256,
          command: `micold-daemon enroll --enroll-url ${enrollUrl} --ca-sha256 ${MOCK_CA_SHA256} --token-file ~/enroll.token`,
          configLine: `[orchestrator]\nurl = "${MOCK_ENROLL_BASE}"\nenroll_url = "${enrollUrl}"\nca_sha256 = "${MOCK_CA_SHA256}"\nenrollment_token_file = "/path/to/enroll.token"`,
        };
      },
      async listEnrollmentTokens() {
        if (!isOwner) throw new ApiError("forbidden");
        return enrollTokens.map((t) => ({ ...t }));
      },
      async revokeEnrollmentToken(tokenId) {
        if (!isOwner) throw new ApiError("forbidden");
        const found = enrollTokens.find((t) => t.tokenId === tokenId);
        if (!found) throw new ApiError("not_found");
        if (found.state !== "pending") throw new ApiError("refused", "not_pending");
        found.state = "revoked";
      },
      async listProvisioners() {
        return provisionerKinds.map((k) => ({ ...k }));
      },
      async listProvisionedDaemons() {
        return [...provisioned.values()].map((e) => ({ ...e.row }));
      },
      async addProvisionedDaemon(name, settings) {
        if (!isOwner) throw new ApiError("forbidden");
        return saveProvisioned(name, settings);
      },
      async editProvisionedDaemon(daemon, settings) {
        if (!isOwner) throw new ApiError("forbidden");
        const entry = provisionedEntry(daemon);
        if (entry.row.state !== "stopped" && entry.row.state !== "failed") throw new ApiError("refused", "not_stopped");
        return saveProvisioned(entry.row.name, settings, daemon);
      },
      async startProvisionedDaemon(daemon) {
        if (!isOwner) throw new ApiError("forbidden");
        const entry = provisionedEntry(daemon);
        if (entry.row.state === "starting") throw new ApiError("refused", "already_starting");
        if (!provisionerKinds.some((k) => k.kind === entry.row.kind && k.offered)) throw new ApiError("refused", "kind_unavailable");
        entry.failure = undefined;
        stepProvisionStart(daemon, 0);
      },
      async stopProvisionedDaemon(daemon, confirmSessions) {
        if (!isOwner) throw new ApiError("forbidden");
        const entry = provisionedEntry(daemon);
        const sessions = provisionedSessions.get(daemon) ?? [];
        if (sessions.length && !sessions.every((s) => confirmSessions?.includes(s))) return { outcome: "confirmation_required", sessions: [...sessions] };
        clearTimeout(provisionTimers.get(daemon));
        const { step: _s, failure: _f, ...row } = entry.row;
        provisionedSessions.delete(daemon);
        putProvisioned(daemon, { ...row, state: "stopped", desired: "stopped" });
        return { outcome: "stopped" };
      },
      async removeProvisionedDaemon(daemon, confirm) {
        if (!isOwner) throw new ApiError("forbidden");
        // A worker's daemon is released by closing its worker (#2915 FR-028).
        provisionedEntry(daemon);
        if (snap.provisioned?.find((p) => p.id === daemon)?.role === "worker") throw new ApiError("refused", "worker_daemon");
        if (!confirm) return { outcome: "confirmation_required", willDelete: ["pod", "volume", "secrets"] };
        clearTimeout(provisionTimers.get(daemon));
        provisioned.delete(daemon);
        provisionedSessions.delete(daemon);
        pushBatch([{ kind: "remove", entity: { type: "provisioned", id: daemon } }]);
        return { outcome: "removed", leftovers: [] };
      },
      async getStartAttempt(daemon) {
        const entry = provisionedEntry(daemon);
        const failure = entry.failure;
        return {
          steps: entry.attempt.map((s) => ({ ...s })),
          ...(failure ? { failure: { step: failure.step, cause: failure.cause, reason: failure.reason, elapsedMs: failure.elapsed_ms } } : {}),
        };
      },
      async replaceProvisionedDaemon(daemon) {
        if (!isOwner) throw new ApiError("forbidden");
        const entry = provisionedEntry(daemon);
        if (entry.row.state !== "version_mismatch") throw new ApiError("refused", "not_mismatched");
        if (provisionedSessions.get(daemon)?.length) throw new ApiError("refused", "has_sessions");
        stepProvisionStart(daemon, 0);
      },
      async listUsers() {
        if (!isOwner) throw new ApiError("forbidden");
        return [...mockUsers].map(([id, role]) => {
          const info = mockUserInfo.get(id)!;
          return { id, name: info.name, role, createdAt: info.createdAt, identities: info.identities.map((i) => ({ ...i })) };
        });
      },
      async createInvite(request) {
        if (!isOwner) throw new ApiError("forbidden");
        const ttl = request.ttlSeconds ?? 604_800;
        if (ttl < 60 || ttl > 2_592_000) throw new ApiError("refused", "invalid_ttl");
        if (request.email !== undefined && !request.email.includes("@")) throw new ApiError("refused", "invalid_email");
        inviteSerial += 1;
        return { token: `inv_mock${inviteSerial}`, expiresAt: MOCK_NOW + ttl };
      },
      async setUserRole(user, role) {
        if (!isOwner) throw new ApiError("forbidden");
        const current = mockUsers.get(user);
        if (current === undefined) throw new ApiError("refused", "unknown_user");
        if (current === "owner" && role !== "owner" && ownersLeft(user) === 0) throw new ApiError("refused", "last_owner");
        mockUsers.set(user, role);
      },
      async removeUser(user) {
        if (!isOwner) throw new ApiError("forbidden");
        const current = mockUsers.get(user);
        if (current === undefined) throw new ApiError("refused", "unknown_user");
        if (current === "owner" && ownersLeft(user) === 0) throw new ApiError("refused", "last_owner");
        mockUsers.delete(user);
      },
      async unlinkIdentity(provider, subject) {
        if (!isOwner) throw new ApiError("forbidden");
        const key = `${provider}:${subject}`;
        if (!mockIdentities.has(key)) throw new ApiError("refused", "unknown_identity");
        if (mockIdentities.size < 2) throw new ApiError("refused", "last_identity");
        mockIdentities.delete(key);
      },
      async revokeDaemon(daemon) {
        if (!isOwner) throw new ApiError("forbidden");
        if (!snap.daemons.some((d) => d.id === daemon)) throw new ApiError("not_found");
        daemonCerts.set(daemon, { state: "revoked", expiresAt: MOCK_NOW + 3600 });
        pushBatch([{ kind: "daemon-status", daemonId: daemon, status: "offline" } as never]);
      },
      async forgetDaemon(daemon) {
        const found = snap.daemons.find((d) => d.id === daemon);
        if (!found) throw new ApiError("refused", "not_permitted");
        if (found.status === "online") throw new ApiError("refused", "daemon_online");
        const projects = new Set(snap.projects.filter((p) => p.daemonId === daemon).map((p) => p.id));
        const locations = new Set(snap.locations.filter((l) => projects.has(l.projectId)).map((l) => l.id));
        const sessions = snap.sessions.filter((s) => locations.has(s.locationId));
        pushBatch([
          ...sessions.map((s) => ({ kind: "remove", entity: { type: "session", id: s.id } }) as const),
          ...[...locations].map((id) => ({ kind: "remove", entity: { type: "location", id } }) as const),
          ...[...projects].map((id) => ({ kind: "remove", entity: { type: "project", id } }) as const),
          { kind: "remove", entity: { type: "daemon", id: daemon } },
        ]);
      },
      async reconnectDaemon(daemon) {
        const found = snap.daemons.find((d) => d.id === daemon);
        if (!found) throw new ApiError("refused", "not_permitted");
        if (found.status === "offline") return;
        // The link ends and the daemon dials again.
        pushBatch([{ kind: "daemon-status", daemonId: daemon, status: "offline" }]);
        setTimeout(() => {
          if (snap.daemons.some((d) => d.id === daemon)) pushBatch([{ kind: "daemon-status", daemonId: daemon, status: "online" }]);
        }, MOCK_RECONNECT_MS);
      },
      async forgetProject(_daemon, project) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("refused", "not_found");
        dropPlaced(project);
        const locations = new Set(snap.locations.filter((l) => l.projectId === project).map((l) => l.id));
        const sessions = snap.sessions.filter((s) => locations.has(s.locationId));
        for (const s of sessions) emit(s.id, { type: "ended", exitStatus: null });
        pushBatch([
          ...sessions.map((s) => ({ kind: "remove", entity: { type: "session", id: s.id } }) as const),
          ...[...locations].map((id) => ({ kind: "remove", entity: { type: "location", id } }) as const),
          { kind: "remove", entity: { type: "project", id: project } },
        ]);
      },
      async listBranches(_daemon, project) {
        const taken = new Set(snap.locations.filter((l) => l.projectId === project).map((l) => l.branch));
        const local = ["main", "develop", ...taken].filter((b, i, all) => all.indexOf(b) === i);
        return [...local.map((name) => ({ name, blocked: taken.has(name) })), { name: "release", remote: "origin", blocked: false }];
      },
      async createWorktree(_daemon, project, branch, _from) {
        const name = branch.trim();
        if (!name) throw new ApiError("refused", "invalid_branch");
        const dir = name.replace(/\//g, "-");
        const id = toLocationId(`${project}#${dir}`);
        if (snap.locations.some((l) => l.id === id)) throw new ApiError("refused", "already_exists");
        pushBatch([{ kind: "upsert", entity: { type: "location", value: { id, projectId: project, name: dir, branch: name, isDefault: false } } }]);
        return id;
      },
      async listIssues(_daemon, project, search) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("refused", "not_found");
        const q = search?.trim().toLowerCase();
        const issues = MOCK_ISSUES.filter((i) => !q || i.title.toLowerCase().includes(q) || String(i.number) === q).map((i) => ({ ...i, labels: [...i.labels] }));
        return q ? { issues, totalOpen: issues.length, complete: false } : { issues, totalOpen: issues.length, complete: true };
      },
      async listTickets(_daemon, project, search) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("refused", "not_found");
        const q = search?.trim().toLowerCase();
        const tickets = MOCK_TICKETS.filter((r) => !q || r.title.toLowerCase().includes(q) || r.key.toLowerCase() === q).map((r) => ({ ...r, labels: [...r.labels] }));
        return { tickets, totalOpen: tickets.length, complete: !q };
      },
      async reviewStatus(_daemon, project) {
        // The second project of each daemon has pull request status off, as a daemon's default is.
        const on = !project.endsWith("-p2");
        const rows = new Map<LocationId, LocationReviewRow>();
        snap.locations
          .filter((l) => l.projectId === project)
          .forEach((l, i) => {
            const pr = on && !l.isDefault ? MOCK_PULL_REQUESTS[i % MOCK_PULL_REQUESTS.length] : undefined;
            rows.set(l.id, pr ? { pullRequest: { ...pr, number: 100 + i, url: `https://github.com/example/app/pull/${100 + i}` } } : {});
          });
        return { rows, pullRequests: on, issues: true };
      },
      async listChanges(_daemon, project, location) {
        const found = snap.locations.find((l) => l.id === location && l.projectId === project);
        if (!found) throw new ApiError("not_found");
        return mockChanges(found.isDefault);
      },
      async fileDiff(_daemon, project, location, file, options) {
        const found = snap.locations.find((l) => l.id === location && l.projectId === project);
        if (!found) throw new ApiError("not_found");
        if (file.path.startsWith("/") || file.path.split("/").includes("..")) throw new ApiError("refused", "invalid_path");
        if (largeDiffLines > 0 && file.path === "src/app.ts") return mockLargeDiff(largeDiffLines);
        return mockDiff(file.path, options?.forceLarge === true);
      },
      async prFileDiff(_daemon, project, location, pr, path, options) {
        const found = snap.locations.find((l) => l.id === location && l.projectId === project);
        if (!found) throw new ApiError("not_found");
        // As the daemon: a pull request's number starts at 1, the project root has none, and status can be off.
        if (pr < 1 || found.isDefault) throw new ApiError("refused", "invalid_input");
        if (project.endsWith("-p2")) throw new ApiError("refused", "github_disabled");
        // The mock's pull request of a worktree is the one `reviewStatus` shows for it.
        const index = snap.locations.filter((l) => l.projectId === project).indexOf(found);
        if (pr !== 100 + index) throw new ApiError("refused", "pr_not_found");
        if (!mockPrChanges().files.some((f) => f.path === path)) throw new ApiError("refused", "not_in_pr");
        const head = MOCK_PULL_REQUESTS[index % MOCK_PULL_REQUESTS.length]!;
        return { diff: mockDiff(path, options?.forceLarge === true), pr: { number: pr, title: head.title, headBranch: found.branch, state: head.state, headCommit: "ab".repeat(20) } };
      },
      async getReview(_daemon, project, location) {
        const found = snap.locations.find((l) => l.id === location && l.projectId === project);
        if (!found) throw new ApiError("not_found");
        return reviewEntry(location);
      },
      async editReview(_daemon, project, location, edit) {
        const found = snap.locations.find((l) => l.id === location && l.projectId === project);
        if (!found) throw new ApiError("not_found");
        reviews.set(location, applyReviewEdit(reviews.get(location) ?? [], edit, () => `00000000-0000-4000-8000-${String(++reviewSeq).padStart(12, "0")}`));
        return reviewEntry(location);
      },
      async listPrChanges(_daemon, project, pr) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("not_found");
        if (pr < 1) throw new ApiError("refused", "invalid_input");
        // The second project of each daemon has pull request status off, as in `reviewStatus`.
        if (project.endsWith("-p2")) throw new ApiError("refused", "github_disabled");
        return mockPrChanges();
      },
      async setReviewed(_daemon, project, location, path, reviewed, pr) {
        const found = snap.locations.find((l) => l.id === location && l.projectId === project);
        if (!found) throw new ApiError("not_found");
        // As the daemon's RelPath::from_wire: no empty, `.` or `..` part, no NUL.
        if (path.includes("\0") || path.split("/").some((p) => p === "" || p === "." || p === "..")) throw new ApiError("refused", "invalid_input");
        // As the daemon: a pull request's number starts at 1, and the project root has no pull requests to mark.
        if (pr !== undefined && (pr < 1 || (reviewed && found.isDefault))) throw new ApiError("refused", "invalid_input");
        const set = marks.get(location) ?? new Set<string>();
        const key = `${pr ?? 0} ${path}`;
        if (reviewed) {
          const files = pr === undefined ? mockChanges(found.isDefault).files : mockPrChanges().files;
          if (!files.some((f) => f.path === path)) throw new ApiError("refused", "not_changed");
          set.add(key);
        } else set.delete(key);
        marks.set(location, set);
        return reviewEntry(location);
      },
      async sendReview(_daemon, project, location, pr) {
        const found = snap.locations.find((l) => l.id === location && l.projectId === project);
        if (!found) throw new ApiError("not_found");
        if (pr !== undefined) {
          if (pr < 1 || found.isDefault) throw new ApiError("refused", "invalid_input");
          const index = snap.locations.filter((l) => l.projectId === project).indexOf(found);
          if (pr !== 100 + index) throw new ApiError("refused", "pr_not_found");
        }
        // The drafts are typed into the session of the location.
        awake((t) => snap.sessions.some((s) => s.id === t.session && s.locationId === location));
        if (!(reviews.get(location) ?? []).some((c) => c.status === "draft" && c.pr === pr)) throw new ApiError("refused", "invalid_input");
        sendDrafts(location, pr);
        return reviewEntry(location);
      },
      async getSettings(daemon) {
        return { ...settingsOf(daemon) };
      },
      async getPlanUsage(daemon) {
        return planUsage.get(daemon) ?? null;
      },
      // The check runs now: the daemon's state as set, or an own sign-in when none was set, checked at the wall clock.
      async refreshClaudeState(daemon) {
        const report: ClaudeStateReport = { ...(claudeStates.get(daemon) ?? { state: "signed_in", method: "own_sign_in" }), checked_at: Math.floor(Date.now() / 1000) };
        claudeStates.set(daemon, report);
        return { ...report };
      },
      async renderPromptTemplate(daemon, project, _location, issueTitle, issueBody) {
        // The project's own default prompt replaces the daemon-wide one (#2277, FR-017).
        const own = registry.find((p) => p.identity === placedAt.get(project)?.identity)?.defaultPrompt;
        // As `PromptTemplate::parse`: an unknown placeholder or a stray brace renders nothing. The mock
        // names no worktree facts: only `{issue_title}` and `{issue_body}` have a value; `{{`/`}}` are braces.
        const parsed = parsePromptTemplate(own ?? settingsOf(daemon).defaultPromptTemplate);
        if (!parsed.ok) return null;
        const text = parsed.segments
          .map((s) => (typeof s === "string" ? s : s.placeholder === "issue_title" ? (issueTitle ?? "") : s.placeholder === "issue_body" ? (issueBody ?? "") : ""))
          .join("");
        return text.trim() ? text : null;
      },
      async updateSettings(daemon, change) {
        // Only the named switches change; a daemon that cannot save refuses (`control.failSettingsSave`).
        if (settingsFailure) throw new ApiError("refused", "io_failed");
        // As the orchestrator does: a template that does not parse is refused and not stored.
        const problem = change.defaultPromptTemplate === undefined ? null : parsePromptTemplate(change.defaultPromptTemplate);
        if (problem && !problem.ok) throw new ApiError("refused", problem.problem.kind === "unknown" ? "unknown_placeholder" : "unbalanced_brace");
        const next = { ...settingsOf(daemon), ...Object.fromEntries(Object.entries(change).filter(([, v]) => v !== undefined)) };
        // The daemon keeps the timeout inside its range (`clamp_env_include_timeout`).
        next.envIncludeTimeoutSecs = Math.min(Math.max(next.envIncludeTimeoutSecs, 1), 60);
        settings.set(daemon, next);
        return { ...next };
      },
      async dismissEnvNotice(daemon) {
        if (!snap.daemons.some((d) => d.id === daemon)) throw new ApiError("refused", "not_permitted");
        envNotices.delete(daemon);
      },
      async getDaemonEnvAllowlist(daemon) {
        if (!snap.daemons.some((d) => d.id === daemon)) throw new ApiError("refused", "not_permitted");
        return { editable: true, names: [...(daemonEnvAllowlists.get(daemon) ?? [])] } satisfies DaemonEnvAllowlist;
      },
      async setDaemonEnvAllowlist(daemon, names) {
        if (!snap.daemons.some((d) => d.id === daemon)) throw new ApiError("refused", "not_permitted");
        const kept = mockEnvNames(names);
        if (settingsFailure) throw new ApiError("refused", "io_failed");
        daemonEnvAllowlists.set(daemon, kept);
        return { editable: true, names: [...kept] };
      },
      async getStartup(daemon) {
        if (!snap.daemons.some((d) => d.id === daemon)) throw new ApiError("refused", "not_found");
        return { ...(startups.get(daemon) ?? { configured: false, restartNeeded: false }) };
      },
      async getStartupScript(daemon) {
        if (!snap.daemons.some((d) => d.id === daemon)) throw new ApiError("refused", "not_permitted");
        return startupScriptOf(daemon);
      },
      async setStartupScript(daemon, script) {
        // As the daemon does (#2061 M6a3b): checked first, then saved; it runs at the next start.
        if (!snap.daemons.some((d) => d.id === daemon)) throw new ApiError("refused", "not_permitted");
        if (script?.source.kind === "inline" && script.source.text.trim() === "") throw new ApiError("refused", "invalid_startup");
        if (script?.source.kind === "file" && !script.source.path.startsWith("/")) throw new ApiError("refused", "invalid_startup");
        if (settingsFailure) throw new ApiError("refused", "io_failed");
        if (script) startupScripts.set(daemon, { ...script });
        else startupScripts.delete(daemon);
        const before = startups.get(daemon);
        const policy = script ? `script ${script.source.kind === "inline" ? "web-startup.sh" : script.source.path}, on_failure ${script.onFailure}, run ${script.run}` : undefined;
        const next: DaemonStartup = { configured: script != null || before?.last != null, restartNeeded: true };
        if (policy != null) next.policy = policy;
        if (before?.last != null) next.last = before.last;
        startups.set(daemon, next);
        return startupScriptOf(daemon);
      },
      async getJiraToken(_daemon, project) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("refused", "not_found");
        return jiraTokens.has(project);
      },
      async setJiraToken(_daemon, project, token) {
        if (!snap.projects.some((p) => p.id === project)) throw new ApiError("refused", "not_found");
        if (token !== null && token.trim() === "") throw new ApiError("refused", "invalid_token");
        if (token === null) jiraTokens.delete(project);
        else jiraTokens.add(project);
        return jiraTokens.has(project);
      },
      async listInterruptedTasks() {
        return interruptedTasks.map((t) => ({ ...t }));
      },
      async restartTask(daemon, task) {
        const left = interruptedTasks.filter((t) => !(t.daemon === daemon && t.task === task));
        if (left.length === interruptedTasks.length) throw new ApiError("not_found");
        interruptedTasks = left;
      },
      async getHeldTokens(daemon) {
        const held = heldTokens.get(daemon);
        if (!held) throw new ApiError("refused", "unsupported");
        return held.map((h) => ({ ...h }));
      },
      async getGithubTokens(daemon) {
        return { ...(githubTokens.get(daemon) ?? { enabled: false, saved: false }) };
      },
      async setGithubTokensEnabled(daemon, enabled) {
        if (settingsFailure) throw new ApiError("refused", "io_failed");
        const next = { ...(githubTokens.get(daemon) ?? { enabled: false, saved: false }), enabled };
        githubTokens.set(daemon, next);
        return { ...next };
      },
      async setGithubToken(daemon, token) {
        if (token !== null && (token.trim() === "" || /\s/.test(token.trim()))) throw new ApiError("refused", "invalid_token");
        if (settingsFailure) throw new ApiError("refused", "io_failed");
        const next = { ...(githubTokens.get(daemon) ?? { enabled: false, saved: false }), saved: token !== null };
        githubTokens.set(daemon, next);
        return { ...next };
      },
      async listGithubTokens() {
        return tokenCopy();
      },
      async addGithubToken(name, value, owner) {
        tokenValue(value);
        if (name.trim() === "") throw new ApiError("invalid_name");
        if (tokenStore.some((t) => t.name === name.trim())) throw new ApiError("duplicate_name");
        tokenSerial += 1;
        tokenStore = [...tokenStore, { id: `token-${tokenSerial}`, name: name.trim(), owner: owner?.trim() || null, saved: true, mappedProjects: [] }].sort((a, b) => a.name.localeCompare(b.name));
        return tokenCopy();
      },
      async replaceGithubToken(token, value, owner) {
        tokenValue(value);
        const found = tokenStore.find((t) => t.id === token);
        if (!found) throw new ApiError("not_found");
        found.owner = owner?.trim() || null;
        found.saved = true;
        return tokenCopy();
      },
      async removeGithubToken(token, confirm) {
        const found = tokenStore.find((t) => t.id === token);
        if (!found) throw new ApiError("not_found");
        if (found.mappedProjects.length > 0 && !confirm) return { kind: "confirm", projects: [...found.mappedProjects] };
        tokenStore = tokenStore.filter((t) => t.id !== token);
        for (const p of registry) if (p.token === token) p.token = null;
        return { kind: "removed", tokens: tokenCopy() };
      },
      async listUpstreamCredentials() {
        return upstreamCopy();
      },
      async addUpstreamCredential(input) {
        const name = input.name.trim();
        upstreamChecked(name, input.url.trim(), input.auth, input.value);
        if (upstreamStore.some((u) => u.name === name)) throw new ApiError("upstream_name_taken");
        const scheme = input.auth.scheme?.trim();
        upstreamStore = [...upstreamStore, { name, url: input.url.trim(), auth: { header: input.auth.header, scheme: scheme ? scheme : null }, saved: true, mappedProjects: [] }].sort((a, b) => a.name.localeCompare(b.name));
        return upstreamCopy();
      },
      async replaceUpstreamCredential(name, patch) {
        const found = upstreamStore.find((u) => u.name === name);
        if (!found) throw new ApiError("not_found");
        upstreamChecked(undefined, patch.url?.trim(), patch.auth, patch.value);
        if (patch.url !== undefined) found.url = patch.url.trim();
        if (patch.auth !== undefined) found.auth = { header: patch.auth.header, scheme: patch.auth.scheme?.trim() || null };
        if (patch.value !== undefined) found.saved = true;
        return upstreamCopy();
      },
      async removeUpstreamCredential(name) {
        if (!upstreamStore.some((u) => u.name === name)) throw new ApiError("not_found");
        upstreamStore = upstreamStore.filter((u) => u.name !== name);
        return upstreamCopy();
      },
      async mapProjectUpstreams(project, names) {
        if (!/^(remote|override|local):.+/.test(project.trim())) throw new ApiError("not_found");
        if (names.some((n) => !upstreamStore.some((u) => u.name === n))) throw new ApiError("not_found");
        for (const u of upstreamStore) {
          u.mappedProjects = u.mappedProjects.filter((p) => p !== project.trim());
          if (names.includes(u.name)) u.mappedProjects = [...u.mappedProjects, project.trim()].sort();
        }
        return upstreamCopy();
      },
      async listProjectRegistry() {
        return registryCopy();
      },
      async updateProject(project, patch) {
        if ((patch.kanban !== undefined || patch.requireApproval !== undefined) && !isOwner) throw new ApiError("forbidden");
        // An operator may set the limits, not the approval (#2814 FR-049).
        if (patch.requireApproval !== undefined && role !== "owner") throw new ApiError("forbidden");
        if (patch.kanban !== undefined) mockKanban(patch.kanban);
        if (!/^(remote|override|local):.+/.test(project.trim())) throw new ApiError("not_found");
        if (patch.token && !tokenStore.some((t) => t.id === patch.token)) throw new ApiError("not_found");
        const identity = project.trim();
        let entry = registry.find((p) => p.identity === identity);
        if (!entry) {
          const name = identity.split(/[/:]/).filter((s) => s !== "").pop() ?? identity;
          entry = registryEntry(identity);
          registry = [...registry, entry].sort((a, b) => a.identity.localeCompare(b.identity));
        }
        if (patch.token !== undefined) {
          entry.token = patch.token;
          for (const t of tokenStore) {
            t.mappedProjects = t.mappedProjects.filter((p) => p !== identity);
            if (t.id === patch.token) t.mappedProjects = [...t.mappedProjects, identity].sort();
          }
        }
        if (patch.repositoryUrl !== undefined) entry.repositoryUrl = patch.repositoryUrl;
        if (patch.defaultBranch !== undefined) entry.defaultBranch = patch.defaultBranch;
        if (patch.gitIdentity !== undefined) entry.gitIdentity = patch.gitIdentity;
        if (patch.envAllowlist !== undefined) entry.envAllowlist = mockEnvNames(patch.envAllowlist);
        if (patch.jira !== undefined) entry.jira = mockJira(patch.jira);
        if (patch.defaultPrompt !== undefined) entry.defaultPrompt = mockProjectPrompt(patch.defaultPrompt);
        if (patch.kanban !== undefined) pushBatch([{ kind: "upsert", entity: { type: "project-board", value: mockBoard(identity, patch.kanban) } }]);
        if (patch.requireApproval !== undefined) {
          const own = patch.kanban ?? snap.projectBoards?.find((b) => b.project === identity)?.own ?? {};
          pushBatch([{ kind: "upsert", entity: { type: "project-board", value: mockBoard(identity, own, patch.requireApproval, true) } }], true);
        }
        if (patch.tracker !== undefined) entry.tracker = { ...patch.tracker, github: { ...patch.tracker.github } };
        if (patch.placements !== undefined) {
          entry.placements = [...patch.placements].sort((a, b) => a.daemon.localeCompare(b.daemon) || a.path.localeCompare(b.path));
        }
        return registryCopy();
      },
      async setProjectJiraToken(project, token) {
        // As the orchestrator: blank or null removes the stored token; the value is never read back (#2341, FR-006).
        if (!isOwner) throw new ApiError("forbidden");
        const entry = registry.find((p) => p.identity === project.trim());
        if (!entry) throw new ApiError("refused", "unknown_project");
        entry.jiraTokenSaved = token !== null && token.trim() !== "";
        return entry.jiraTokenSaved;
      },
      async dismissTrackerNotice(project) {
        if (!isOwner) throw new ApiError("forbidden");
        const entry = registry.find((p) => p.identity === project.trim());
        if (!entry) throw new ApiError("refused", "unknown_project");
        if (entry.tracker?.notice) entry.tracker = { ...entry.tracker, notice: null, noticeDismissed: true };
      },
      async deleteProject(project, removeCredentials) {
        if (!isOwner) throw new ApiError("forbidden");
        const identity = project.trim();
        const entry = registry.find((p) => p.identity === identity);
        if (!entry) throw new ApiError("refused", "unknown_project");
        if (entry.placements.length > 0) throw new ApiError("refused", "still_placed");
        const upstreams = upstreamStore.filter((u) => u.mappedProjects.length > 0 && u.mappedProjects.every((p) => p === identity)).map((u) => u.name);
        const sole = entry.jiraTokenSaved ? [...upstreams, JIRA_TOKEN_CREDENTIAL] : upstreams;
        const confirmed = [...new Set(removeCredentials)].sort();
        if (confirmed.join("\n") !== [...sole].sort().join("\n")) throw new ApiError("refused", "credentials_changed");
        registry = registry.filter((p) => p !== entry);
        for (const t of tokenStore) t.mappedProjects = t.mappedProjects.filter((p) => p !== identity);
        upstreamStore = upstreamStore.filter((u) => !upstreams.includes(u.name));
        for (const u of upstreamStore) u.mappedProjects = u.mappedProjects.filter((p) => p !== identity);
        return registryCopy();
      },
      async addProjectRepository(project, url, defaultBranch) {
        const entry = repositoryProject(project);
        const trimmed = url.trim();
        if (!/^(https:\/\/|ssh:\/\/|git@)[^\s]+$/.test(trimmed)) throw new ApiError("refused", "invalid_repository_url");
        if (entry.repositories.some((r) => r.url === trimmed)) throw new ApiError("refused", "duplicate_repository");
        if (registry.some((p) => p !== entry && p.repositories.some((r) => r.url === trimmed))) throw new ApiError("refused", "repository_in_use");
        entry.repositories = [...entry.repositories, { id: `repo-${++repositorySerial}`, label: mockRepositoryLabel(trimmed, entry.repositories), url: trimmed, defaultBranch: defaultBranch?.trim() || null, harness: false }];
        return repositoriesChanged(entry);
      },
      async removeProjectRepository(project, repository) {
        const entry = repositoryProject(project);
        const found = entry.repositories.find((r) => r.id === repository);
        if (!found) throw new ApiError("refused", "unknown_repository");
        if (entry.repositories.length === 1) throw new ApiError("refused", "last_repository");
        if (found.harness) throw new ApiError("refused", "harness_repository");
        entry.repositories = entry.repositories.filter((r) => r !== found);
        return repositoriesChanged(entry);
      },
      async setProjectHarness(project, repository) {
        const entry = repositoryProject(project);
        if (!entry.repositories.some((r) => r.id === repository)) throw new ApiError("refused", "unknown_repository");
        entry.repositories = entry.repositories.map((r) => ({ ...r, harness: r.id === repository }));
        return repositoriesChanged(entry);
      },
      async listProjectWarnings(project) {
        if (!registry.some((p) => p.identity === project.trim())) throw new ApiError("refused", "unknown_project");
        return [];
      },
      async listCoordinators() {
        return (snap.coordinators ?? []).map((c) => JSON.parse(JSON.stringify(c)) as CoordinatorView);
      },
      async createCoordinator(name, projects, choices) {
        if (!isOwner) throw new ApiError("forbidden");
        const trimmed = name.trim();
        if (trimmed === "" || trimmed.length > 64) throw new ApiError("refused", "invalid_name");
        if (trimmed === "implicit") throw new ApiError("refused", "reserved_name");
        if ((snap.coordinators ?? []).some((c) => c.name === trimmed)) throw new ApiError("refused", "duplicate_name");
        const selection = mockSelection(projects);
        const id = `coord-${++coordinatorSerial}`;
        const view: CoordinatorView = { id, name: trimmed, projects: selection, runtime: { attempts: 0, state: "not_started" }, ...(choices ? { choices } : {}) };
        const all = [...(snap.coordinators ?? []), view].sort((a, b) => a.name.localeCompare(b.name));
        const at = all.indexOf(view);
        pushBatch([{ kind: "upsert", entity: { type: "coordinator", value: view }, ...(at > 0 ? { afterKey: all[at - 1]!.id } : {}) } as ChangeInput]);
        return { id, name: trimmed, projects: selection, ...(choices ? { choices } : {}) };
      },
      async setCoordinatorChoices(coordinator, choices) {
        if (!isOwner) throw new ApiError("forbidden");
        const next: CoordinatorView = { ...coordinatorOf(coordinator), choices };
        pushBatch([{ kind: "upsert", entity: { type: "coordinator", value: next } }]);
        return { id: next.id, name: next.name, projects: next.projects, choices };
      },
      async setCoordinatorAutoFix(coordinator, on) {
        // Owner and operator (#3072 FR-003).
        if (role === "viewer") throw new ApiError("forbidden");
        const view = coordinatorOf(coordinator);
        const next: CoordinatorView = { ...view, auto_fix: on };
        // The tasks without a value of their own follow.
        const follows = (snap.tasks ?? []).filter((t) => t.coordinator === coordinator && (t.auto_fix?.value ?? "default") === "default");
        const tasks = follows.map((t): TaskRow => ({ ...t, auto_fix: { value: "default", in_force: on } }));
        if ((view.auto_fix ?? true) !== on) {
          pushBatch([{ kind: "upsert", entity: { type: "coordinator", value: next } }, ...tasks.map((value): ChangeInput => ({ kind: "upsert", entity: { type: "task", value } }))], true);
        }
        const { runtime: _runtime, ...row } = next;
        return structuredClone(row);
      },
      async setDefaultModel(of, model) {
        if (role === "viewer" || !isOwner) throw new ApiError("forbidden");
        if (settingsFailure) throw new ApiError("internal");
        if (model !== null && !modelValues(undefined, undefined, "default").includes(model)) throw new ApiError("refused", "invalid_choice");
        const now = snap.defaultModels ?? { coordinator: null, worker: null };
        const next = { ...now, [of]: model };
        if (next[of] !== now[of]) pushBatch([{ kind: "default-models", defaultModels: next }]);
        return { ...next };
      },
      async setCoordinatorProjects(coordinator, projects, confirm) {
        if (!isOwner) throw new ApiError("forbidden");
        const view = coordinatorOf(coordinator);
        const selection = mockSelection(projects);
        if (view.settings?.approval.value === "not_required" && selection.some((p) => !view.projects.includes(p))) {
          ownerOnly();
          const outdated = unconfirmed({ kind: "projects", coordinator, projects: selection }, confirm);
          if (outdated) return outdated;
        }
        pushBatch([{ kind: "upsert", entity: { type: "coordinator", value: { ...view, projects: selection } } }], true);
        return { outcome: "saved", row: rowOf(coordinatorOf(coordinator)) };
      },
      async setCoordinatorSetting(coordinator, change, confirm) {
        if (role === "viewer" || !isOwner) throw new ApiError("forbidden");
        ownerOnly();
        const view = coordinatorOf(coordinator);
        const outdated = unconfirmed({ kind: "coordinator", coordinator, value: change.value }, confirm);
        if (outdated) return outdated;
        const settings = coordinatorSettings(snap, view);
        const approval = { projects: [], ...(change.value ? { value: change.value } : {}) };
        pushBatch([{ kind: "upsert", entity: { type: "coordinator", value: { ...view, settings: { ...settings, approval } } } }], true);
        return { outcome: "saved", row: rowOf(coordinatorOf(coordinator)) };
      },
      async setTaskSetting(task, change, confirm) {
        if (role === "viewer") throw new ApiError("forbidden");
        ownerOnly();
        const row = liveTask(task);
        const outdated = unconfirmed({ kind: "task", task, value: change.value }, confirm);
        if (outdated) return outdated;
        const { choices, changed } = choicesAfter(row, change.value);
        taskChoices = choices;
        if (changed) pushBatch([], true);
        return { outcome: "saved", row: structuredClone(liveTask(task)) };
      },
      async previewApproval(change) {
        ownerOnly();
        return approvalPreview(change);
      },
      startCoordinatorSession: async (coordinator) => startCoordinator(coordinator),
      startCoordinator: async (coordinator) => startCoordinator(coordinator),
      async discardWorkerPod(unit, seen) {
        if (!isOwner) throw new ApiError("forbidden");
        const child = keptChild(unit, ["kept", "unreachable"]);
        const loss = lossOf(child);
        if (loss.digest !== seen) return { outcome: "loss", workers: [loss] };
        const { pod: _p, ...released } = child;
        pushBatch([{ kind: "upsert", entity: { type: "child", value: released } }]);
        return { outcome: "discarded" };
      },
      async continueAtLastSize(unit) {
        if (!isOwner || role === "viewer") throw new ApiError("forbidden");
        const child = (snap.children ?? []).find((c) => c.unit === unit);
        const last = child?.pod?.last_size;
        if (child && last?.stage === "starting") return;
        if (!child?.pod || last?.stage !== "waits") throw new ApiError("refused", "not_waiting_for_room");
        if (!last.can_choose) throw new ApiError("refused", "last_size_unknown");
        const starting = { stage: "starting" as const, size: last.size, out_of_memory: last.out_of_memory };
        pushBatch([{ kind: "upsert", entity: { type: "child", value: { ...child, pod: { ...child.pod, state: "running", cause: null, last_size: starting } } } }]);
      },
      async startWorkerSession(unit) {
        if (!isOwner) throw new ApiError("forbidden");
        awake((t) => t.unit === unit);
        const child = (snap.children ?? []).find((c) => c.unit === unit);
        if (!child) throw new ApiError("not_found");
        // As the orchestrator: one on a shared daemon has no pod and is started too (#2904).
        if (child.pod && child.pod.state !== "running") keptChild(unit);
        // One without a pod gets it back first (#2968).
        const without = child.pod?.without_pod;
        if (without) pushBatch([{ kind: "upsert", entity: { type: "child", value: { ...child, pod: { ...child.pod!, cause: null, without_pod: { ...without, coming_back: "starting" } } } } }]);
      },
      async removeCoordinator(coordinator, acceptLoss = []) {
        if (!isOwner) throw new ApiError("forbidden");
        const view = coordinatorOf(coordinator);
        const losses = (snap.children ?? []).filter((c) => c.coordinator === view.id && c.pod?.unsaved).map(lossOf);
        if (losses.some((l) => !acceptLoss.includes(l.unit))) return { outcome: "loss", workers: losses };
        // As the orchestrator: its children and questions leave with it (contracts/client-api.md, Feed);
        // its tasks stay on their projects' boards (#3031).
        pushBatch([
          { kind: "remove", entity: { type: "coordinator", id: view.id } },
          ...(snap.children ?? []).filter((c) => c.coordinator === view.id).map((c) => ({ kind: "remove" as const, entity: { type: "child" as const, id: c.unit } })),
          ...(snap.questions ?? []).filter((q) => q.coordinator === view.id).map((q) => ({ kind: "remove" as const, entity: { type: "question" as const, id: q.request_id } })),
          ...(snap.prs ?? []).filter((p) => p.coordinator === view.id).map((p) => ({ kind: "remove" as const, entity: { type: "pr" as const, id: p.key } })),
        ]);
        return { outcome: "removed" };
      },
      async listChildren(coordinator) {
        coordinatorOf(coordinator);
        return (snap.children ?? []).filter((c) => c.coordinator === coordinator).map((c) => structuredClone(c));
      },
      async listQueue(coordinator) {
        coordinatorOf(coordinator);
        return (snap.tasks ?? []).filter((t) => t.coordinator === coordinator).map((t) => structuredClone(t));
      },
      async listPrs(coordinator) {
        coordinatorOf(coordinator);
        return (snap.prs ?? []).filter((p) => p.coordinator === coordinator).map((p) => structuredClone(p));
      },
      async getTokenUse(subject, period) {
        const nothing = subject.kind === "session" ? MOCK_NOTHING.find((n) => mockNothingSession(n) === subject.id) : undefined;
        if (nothing) return mockNothingView(subject, nothing);
        const coordinatorName = (id: string) => (snap.coordinators ?? []).find((c) => c.id === id)?.name ?? null;
        if (subject.kind === "project") {
          const project = registry.find((p) => p.identity === subject.id);
          if (!project) throw new ApiError("not_found");
          const theirs = (snap.coordinators ?? []).filter((c) => c.projects.includes(subject.id)).map((c) => ({ id: c.id, name: c.name }));
          return applyMarks(mockProjectTokenUse(subject, project.name, period, [...theirs, { id: MOCK_REMOVED_COORDINATOR, name: null }]), tokenMarks.get(`project:${subject.id}`));
        }
        if (subject.kind === "coordinator") {
          const name = coordinatorName(subject.id);
          if (name === null && subject.id !== MOCK_REMOVED_COORDINATOR) throw new ApiError("not_found");
          return applyMarks(mockCoordinatorTokenUse(subject, name, period), tokenMarks.get(`coordinator:${subject.id}`));
        }
        // A worker's session, which its coordinator's children name, has figures too.
        const session = () => snap.sessions.find((x) => x.id === subject.id)?.name ?? (snap.children ?? []).find((c) => c.session === subject.id)?.session;
        const task = subject.kind === "task" ? (snap.tasks ?? []).find((t) => t.id === subject.id) : undefined;
        const name = (subject.kind === "task" ? task?.title : session()) ?? MOCK_ROWS[subject.id];
        if (name === undefined) throw new ApiError("not_found");
        // The coordinator that handed the task out, also one that is gone.
        return mockTokenUse(subject, name, task?.coordinator ? [{ id: task.coordinator, name: coordinatorName(task.coordinator) }] : []);
      },
      async markSuggestion(subject, rule, key, state) {
        if (role === "viewer") throw new ApiError("forbidden");
        const late = typeof state === "object" && state.done > Math.floor(Date.now() / 86_400_000);
        if ((subject.kind !== "project" && subject.kind !== "coordinator") || late || !MOCK_RULES.includes(rule)) throw new ApiError("refused", "invalid");
        const known =
          subject.kind === "project"
            ? registry.some((p) => p.identity === subject.id)
            : subject.id === MOCK_REMOVED_COORDINATOR || (snap.coordinators ?? []).some((c) => c.id === subject.id);
        if (!known) throw new ApiError("not_found");
        const of = `${subject.kind}:${subject.id}`;
        const marked: MockMarks = tokenMarks.get(of) ?? new Map();
        tokenMarks.set(of, marked.set(markKey(rule, key), { rule, key, state }));
        pushBatch([{ kind: "token-use", session: "", [subject.kind]: subject.id } as ChangeInput]);
      },
      async getTaskPlan(task) {
        const plan = taskPlans.get(task);
        if (!plan) throw new ApiError("refused", "not_found");
        return { ...plan };
      },
      async getTaskSteps(task) {
        const steps = await taskSteps.get(task);
        if (!steps) throw new ApiError("refused", "not_found");
        return structuredClone(steps);
      },
      async getProjectFlow(project) {
        const entry = registry.find((p) => p.identity === project);
        if (!entry) throw new ApiError("refused", "not_found");
        const set = projectFlows.get(project);
        const flow = await (typeof set === "function" ? set() : (set ?? lightFlow(entry.name)));
        return structuredClone(flow);
      },
      async reorderQueueTask(task, position) {
        if (!isOwner) throw new ApiError("forbidden");
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        if (row.phase !== "todo") throw new ApiError("refused", ended(row) ? "task_finished" : "task_running");
        // As the orchestrator: `position` counts the queue's unfinished tasks only, in position order
        // (ties in feed order); the feed lists a queue in position order, so the first
        // changed row stays where it is and the others are placed again after it.
        const queue = (snap.tasks ?? []).filter((t) => t.coordinator === row.coordinator && !ended(t)).sort((a, b) => a.position - b.position);
        const rest = queue.filter((t) => t.id !== task);
        rest.splice(Math.min(position, rest.length), 0, row);
        const changed: TaskRow[] = rest.map((t, at) => ({ ...t, position: at })).filter((t, at) => queue[at]?.id !== t.id || queue.find((q) => q.id === t.id)?.position !== at);
        pushBatch([
          ...changed.slice(1).map((t) => ({ kind: "remove" as const, entity: { type: "task" as const, id: t.id } })),
          ...changed.map((t, at) => ({ kind: "upsert" as const, entity: { type: "task" as const, value: t }, ...(at === 0 ? {} : { afterKey: changed[at - 1]!.id }) })),
        ]);
        return structuredClone({ ...row, position: Math.min(position, rest.length - 1) });
      },
      async cancelQueueTask(task) {
        if (!isOwner) throw new ApiError("forbidden");
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        if (row.phase !== "todo") throw new ApiError("refused", ended(row) ? "task_finished" : "task_running");
        const { waiting: _waiting, blocks: _blocks, ...rest } = row;
        const next: TaskRow = { ...rest, phase: "cancelled", phase_since: Math.floor(Date.now() / 1000), holds_slot: false };
        const dependents: TaskRow[] = (snap.tasks ?? [])
          .filter((t) => t.after === task && !ended(t))
          .map(({ waiting: _was, ...t }) => ({ ...t, blocks: [...(t.blocks ?? []).filter((b) => b.cause !== "dependency"), { cause: "dependency" }] }));
        pushBatch([next, ...dependents].map((t) => ({ kind: "upsert" as const, entity: { type: "task" as const, value: t } })));
        return structuredClone(next);
      },
      async getFirstRoom(task) {
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        if (ended(row)) throw new ApiError("refused", "task_finished");
        const after = row.waiting?.cause === "dependency" || row.waiting?.cause === "on_hold_dependency" ? snap.tasks?.find((t) => t.id === row.after) : undefined;
        return structuredClone({ task, ...firstRoom(row), ...(after ? { after: { task: after.id, title: after.title, ...(after.hold ? { on_hold: true } : {}) } } : {}) });
      },
      async runTaskFirst(task, hold) {
        const row = orderable(task);
        if (hold.length > 200 || hold.includes(task)) throw new ApiError("refused", "invalid_argument");
        const before = chainBefore(row);
        if (hold.some((id) => before.has(id))) throw new ApiError("refused", "held_dependency");
        const picked = (snap.tasks ?? []).filter((t) => hold.includes(t.id) && !ended(t) && !t.hold).map((t) => onHold(t, task));
        const { hold: held, first: _first, ...rest } = row;
        const since = Math.floor(Date.now() / 1000);
        const back: Partial<TaskRow> = !held ? {} : row.phase === "todo" ? { holds_slot: true } : { waits_since: since };
        const next: TaskRow = { ...rest, ...back, first: { place: 1, since, by: { kind: "user", name: "you" } } };
        const dependents = (snap.tasks ?? []).filter((t) => picked.some((p) => p.id === t.after) && t.waiting?.cause === "dependency").map((t): TaskRow => ({ ...t, waiting: { cause: "on_hold_dependency" } }));
        const gone = [task, ...picked.map((p) => p.id)];
        const rows = pushFirst([...picked, ...dependents.filter((d) => !gone.includes(d.id)), next], [task, ...firstOrder().filter((id) => !gone.includes(id))]);
        return structuredClone(rows.find((t) => t.id === task)!);
      },
      async clearTaskFirst(task) {
        const row = orderable(task);
        if (!row.first) return structuredClone(row);
        const { first: _first, ...next } = row;
        pushFirst([next], firstOrder().filter((id) => id !== task));
        return structuredClone(next);
      },
      async holdTask(task) {
        const row = orderable(task);
        if (row.hold) return structuredClone(row);
        const order = firstOrder().filter((id) => id !== task);
        const next = onHold(row);
        pushOrdered(next, "on_hold_dependency");
        if (row.first) pushFirst([], order);
        return structuredClone(next);
      },
      async setTaskAutoFix(task, value) {
        if (role === "viewer") throw new ApiError("forbidden");
        const row = liveTask(task);
        const all = (snap.coordinators ?? []).find((c) => c.id === row.coordinator)?.auto_fix ?? true;
        const next: TaskRow = { ...row, auto_fix: { value, in_force: value === "default" ? all : value === "on" } };
        if ((row.auto_fix?.value ?? "default") !== value) pushBatch([{ kind: "upsert", entity: { type: "task", value: next } }]);
        return structuredClone(next);
      },
      async resumeTask(task) {
        const row = orderable(task);
        if (!row.hold) return structuredClone(row);
        const { hold: _hold, ...rest } = row;
        const full = (snap.tasks ?? []).filter((t) => t.project === row.project && t.phase === row.phase && t.holds_slot).length >= phaseLimit(row);
        // No rule here gives room: a test pushes what the runtime does next.
        const next: TaskRow =
          row.phase === "todo" ? { ...rest, holds_slot: true }
          : { ...rest, waits_since: Math.floor(Date.now() / 1000), waiting: full ? phaseWait(row.project, row.phase as Phase) : { cause: "machine" } };
        pushOrdered(next, "dependency");
        return structuredClone(next);
      },
      async removeTaskDependency(task) {
        if (!isOwner) throw new ApiError("forbidden");
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        const blocks = row.blocks ?? [];
        if (!blocks.some((b) => b.cause === "dependency")) throw new ApiError("refused", "not_blocked");
        const { after: _after, blocks: _blocks, ...rest } = row;
        const left = blocks.filter((b) => b.cause !== "dependency");
        const next: TaskRow = { ...rest, ...(left.length > 0 ? { blocks: left } : {}) };
        pushBatch([{ kind: "upsert", entity: { type: "task", value: next } }]);
        return structuredClone(next);
      },
      async sendTaskFeedback(task, { note, requestChanges, withComments, heads }) {
        if (!isOwner) throw new ApiError("forbidden");
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        if (row.hold) throw new ApiError("refused", "on_hold");
        if (!row.session) throw new ApiError("refused", "no_worker");
        if (!note?.trim() && !withComments) throw new ApiError("refused", "note_required");
        if (new TextEncoder().encode(note ?? "").length > 16 * 1024) throw new ApiError("refused", "too_large");
        if (!requestChanges) return structuredClone(row);
        if (row.phase !== "ci" && row.phase !== "review_ship") throw new ApiError("refused", "not_in_review");
        return this.decideTask(task, "request_changes", heads ?? [], note?.trim() || "see the comments");
      },
      async decideTask(task, decision, heads, note) {
        if (!isOwner || (decision === "approve" && role !== "owner")) throw new ApiError("forbidden");
        if (decision !== "approve" && !note?.trim()) throw new ApiError("refused", "note_required");
        if (new TextEncoder().encode(note ?? "").length > 16 * 1024) throw new ApiError("refused", "too_large");
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        if (row.phase !== "review_ship" && !(row.phase === "ci" && decision === "request_changes")) throw new ApiError("refused", "not_in_review");
        if (row.hold && (decision === "approve" || decision === "request_changes")) throw new ApiError("refused", "on_hold");
        // Changes asked for in an earlier stay are shown still, and decide nothing.
        const held = row.decision;
        if (held?.kind === "approve" || (held?.kind === "auto" && held.merging) || (held?.kind === "changes" && held.at >= row.phase_since)) throw new ApiError("refused", "already_decided");
        // Only the latest pull request of each repository counts; an older one left open does not.
        const linked = (snap.prs ?? []).filter((p) => row.unit != null && p.units?.includes(row.unit));
        const prs = linked.filter((p) => p.state === "open" && !linked.some((q) => q.repository === p.repository && q.number > p.number));
        const at = (h: DecidedHead[]) => h.map((x) => `${x.repository}#${x.number}@${x.head}`).sort().join(" ");
        // Without an open one there is nothing to approve, and still something to send back or reject.
        if ((prs.length === 0 && decision === "approve") || at(heads) !== at(prs.map((p) => ({ repository: p.repository, number: p.number, head: p.head_full ?? "" })))) throw new ApiError("refused", "heads_changed");
        const now = Math.floor(Date.now() / 1000);
        const kind = decision === "request_changes" ? "changes" : decision;
        const { waiting: _waiting, ...rest } = row;
        const decided: TaskRow = { ...rest, decision: { kind, by: "you", at: now, merging: false } };
        const { unit: _unit, session: _session, steps: _steps, refused_reports: _refused, ...fresh } = decided;
        // No rule here merges: a test pushes what the runtime does next.
        const next: TaskRow =
          decision === "approve" ? { ...decided, ...(prs.some((p) => reviewRequired.has(p.key)) ? { waiting: { cause: "github_review" as const } } : {}) }
          : decision === "request_changes" ? (returnHasRoom(row.project) ? { ...decided, phase: "implement", phase_since: now } : { ...decided, returning: true, waiting: phaseWait(row.project, "implement") })
          : decision === "reject_close" ? { ...decided, phase: "rejected", phase_since: now, holds_slot: false }
          : { ...fresh, phase: "todo", phase_since: now };
        pushBatch([{ kind: "upsert", entity: { type: "task", value: next } }]);
        return structuredClone(next);
      },
      async withdrawApproval(task) {
        if (!isOwner || role !== "owner") throw new ApiError("forbidden");
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        const merged = (snap.prs ?? []).some((p) => row.unit != null && p.units?.includes(row.unit) && p.state === "merged");
        if (row.decision?.kind !== "approve") throw new ApiError("refused", row.phase === "done" && merged ? "already_merged" : "not_approved");
        if (row.decision.merging) throw new ApiError("refused", "merge_under_way");
        if (merged) throw new ApiError("refused", "already_merged");
        if (taskApproval(snap, row, taskChoices).in_force === "not_required") throw new ApiError("refused", "merges_without_approval");
        const { decision: _decision, waiting: _waiting, ...rest } = row;
        const next: TaskRow = { ...rest, waiting: { cause: "decision" } };
        pushBatch([{ kind: "upsert", entity: { type: "task", value: next } }]);
        return structuredClone(next);
      },
      async retryMerge(task) {
        if (!isOwner) throw new ApiError("forbidden");
        const row = (snap.tasks ?? []).find((t) => t.id === task);
        if (!row) throw new ApiError("refused", "not_found");
        if (row.hold) throw new ApiError("refused", "on_hold");
        if (row.phase !== "review_ship" || (row.decision?.kind !== "approve" && row.decision?.kind !== "auto")) throw new ApiError("refused", "not_approved");
        const refused = row.waiting?.cause === "merge_refused";
        if (!refused && !row.decision.error) return structuredClone(row);
        const { waiting, decision, ...rest } = row;
        const { error: _error, ...kept } = decision;
        const next: TaskRow = { ...rest, ...(refused || waiting === undefined ? {} : { waiting }), decision: kept };
        pushBatch([{ kind: "upsert", entity: { type: "task", value: next } }]);
        return structuredClone(next);
      },
      async answerQuestion(requestId, answer) {
        if (!isOwner) throw new ApiError("forbidden");
        const question = (snap.questions ?? []).find((q) => q.request_id === requestId);
        if (!question) throw new ApiError("refused", "not_found");
        if (question.proposal) throw new ApiError("refused", "use_the_proposal");
        if (question.status === "answered") throw new ApiError("refused", "already_answered");
        if (question.status !== "pending") throw new ApiError("refused", "question_closed");
        const text = "text" in answer ? answer.text.trim() : answer.option;
        if (text === "" || ("option" in answer && !question.options.includes(answer.option))) throw new ApiError("refused", "invalid_answer");
        // A go-ahead takes no words of the user's own (#3072), and the answered question no longer says what it was about.
        const { go_ahead: goAhead, ...asked } = question;
        if (goAhead && !("option" in answer)) throw new ApiError("refused", "invalid_answer");
        const next: QuestionRow = { ...asked, status: "answered", answered_by: { kind: "user", name: "you" }, answer: text };
        // As the orchestrator: the answer to the bounce limit's question sets the item's count to 0 (#2814 FR-035).
        const limited = question.user_only ? (snap.tasks ?? []).filter((t) => t.unit === question.asker_unit && t.blocks?.some((b) => b.cause === "bounce_limit")) : [];
        const freed = limited.map(({ bounces: _bounces, blocks, ...rest }): TaskRow => {
          const left = blocks!.filter((b) => b.cause !== "bounce_limit");
          return { ...rest, ...(left.length > 0 ? { blocks: left } : {}) };
        });
        const held = goAhead ? (snap.tasks ?? []).filter((t) => t.id === goAhead.task && t.go_ahead) : [];
        const answered = held.map(({ go_ahead: mark, blocks, ...rest }): TaskRow => {
          if (text === "Leave it") return { ...rest, ...(blocks ? { blocks } : {}), go_ahead: { ...mark!, left_by: "you" } };
          const left = (blocks ?? []).filter((b) => b.cause !== "go_ahead");
          return { ...rest, ...(left.length > 0 ? { blocks: left } : {}), phase: "implement" };
        });
        pushBatch([{ kind: "upsert", entity: { type: "question", value: next } }, ...[...freed, ...answered].map((value) => ({ kind: "upsert" as const, entity: { type: "task" as const, value } }))]);
        return structuredClone(next);
      },
      async dismissQuestion(requestId) {
        if (!isOwner) throw new ApiError("forbidden");
        const question = (snap.questions ?? []).find((q) => q.request_id === requestId);
        if (!question) throw new ApiError("refused", "not_found");
        if (question.status !== "asker_gone") throw new ApiError("refused", "question_closed");
        const next: QuestionRow = { ...question, status: "dismissed" };
        pushBatch([{ kind: "upsert", entity: { type: "question", value: next } }]);
        return structuredClone(next);
      },
      async answerWorkerProposal(id, answer, note) {
        if (role === "viewer" || !isOwner) throw new ApiError("forbidden");
        if (crossing.length > 0) pushBatch(crossing.splice(0));
        const question = (snap.questions ?? []).find((q) => q.request_id === id);
        const proposal = question?.proposal;
        if (!question || !proposal) throw new ApiError("refused", "not_found");
        if (note !== undefined && (answer === "confirm" || note.length > 2000)) throw new ApiError("refused", "invalid_answer");
        if (proposal.state !== "open") return { outcome: lateOutcome(proposal, question), question: structuredClone(question) };
        const confirmed = answer === "confirm";
        if (confirmed && proposalFailure !== null) return { outcome: { outcome: "not_written", why: proposalFailure }, question: structuredClone(question) };
        const closed: QuestionRow = {
          ...question,
          status: "answered",
          answered_by: { kind: "user", name: "you" },
          answer: confirmed ? "Confirm" : "Decline",
          proposal: { ...proposal, state: confirmed ? "confirmed" : "declined", affects: { workers: 0, restarts: 0 }, ...(note ? { note } : {}) },
        };
        pushBatch([{ kind: "upsert", entity: { type: "question", value: closed } }]);
        if (confirmed) changeWorkers(proposal.project, { setting: proposal.setting, new_value: proposal.new_value ?? null, reason: proposal.reason, coordinator: proposal.coordinator });
        return { outcome: { outcome: confirmed ? "confirmed" : "declined" }, question: structuredClone(closed) };
      },
      async proposalRoom(id) {
        const proposal = (snap.questions ?? []).find((q) => q.request_id === id)?.proposal;
        if (proposal?.state !== "open") throw new ApiError("refused", "not_open");
        const sized = ["memory", "memory_request", "cpu"].includes(proposal.setting);
        const answer = sized ? (proposalRooms.get(id) ?? "unknown") : "not_a_larger_size";
        if (answer === "unavailable") throw new ApiError("unavailable");
        if (answer === "not_a_larger_size") throw new ApiError("refused", answer);
        return { answer, at: Math.floor(Date.now() / 1000) };
      },
      async workerSettings(project, before) {
        const { settings, changes } = workersOf(project);
        const from = before === undefined ? 0 : changes.findIndex((c) => c.id === before) + 1;
        const proposals = (snap.questions ?? []).flatMap((q) => (q.proposal && q.proposal.project === project && ["open", "applying"].includes(q.proposal.state) ? [q.proposal] : []));
        return structuredClone({ project, settings, proposals, changes: changes.slice(from, from + WORKER_CHANGES_PAGE), more_changes: changes.length > from + WORKER_CHANGES_PAGE });
      },
      async revertWorkerChange(id) {
        if (role === "viewer" || !isOwner) throw new ApiError("forbidden");
        const found = [...workerTuning].find(([, view]) => view.changes.some((c) => c.id === id));
        if (!found) throw new ApiError("refused", "not_found");
        const [project, { changes }] = found;
        const change = changes.find((c) => c.id === id)!;
        if (!change.in_force) return { outcome: "not_in_force" };
        if (proposalFailure !== null) return { outcome: "not_written", why: proposalFailure };
        const named = (value: string | null | undefined) => value ?? "default";
        changeWorkers(project, { setting: change.setting, new_value: change.old_value ?? null, reason: `Takes back the change from ${named(change.old_value)} to ${named(change.new_value)}.`, reverts: id });
        return { outcome: "reverted" };
      },
      async listStateFiles(coordinator) {
        return [...areaOf(coordinator)].map(([path, text]) => ({ path, size: new TextEncoder().encode(text).length, editable: writable(path) })).sort((a, b) => a.path.localeCompare(b.path));
      },
      async readStateFile(coordinator, path) {
        const content = areaOf(coordinator).get(path);
        if (content === undefined) throw new ApiError("refused", "file_missing");
        return { content, version: versionOf(content), editable: writable(path) };
      },
      async writeStateFile(coordinator, path, content, base) {
        if (role === "viewer") throw new ApiError("forbidden");
        const area = areaOf(coordinator);
        if (!writable(path)) throw new ApiError("refused", "invalid_area_path");
        const now = area.get(path);
        if ((now === undefined ? undefined : versionOf(now)) !== base) {
          return { outcome: "conflict", ...(now === undefined ? {} : { content: now, version: versionOf(now) }) };
        }
        area.set(path, content);
        return { outcome: "written", version: versionOf(content) };
      },
      async implementationRules(project) {
        return rulesOf(project);
      },
      async setImplementationRules(project, text, base) {
        if (role === "viewer") throw new ApiError("forbidden");
        if (rulesOf(project).version !== base) return { saved: false, rules: rulesOf(project) };
        stateRules.set(project, text.trim());
        return { saved: true, rules: rulesOf(project) };
      },
      async getLabelMapping(daemon) {
        return (labelMappings.get(daemon) ?? DEFAULT_LABEL_MAPPING).map((e) => ({ ...e }));
      },
      async setLabelMapping(daemon, entries) {
        const seen = new Set<string>();
        for (const e of entries) {
          const key = e.label.trim().toLowerCase();
          if (key === "" || seen.has(key)) throw new ApiError("refused", "invalid_mapping");
          seen.add(key);
          if (!COMMIT_TYPES.includes(e.type.trim())) throw new ApiError("refused", "invalid_mapping");
        }
        if (settingsFailure) throw new ApiError("refused", "io_failed");
        const saved = entries.map((e) => ({ label: e.label.trim(), type: e.type.trim() }) as LabelType);
        labelMappings.set(daemon, saved);
        return saved.map((e) => ({ ...e }));
      },
      connection: { get: () => connection, subscribe: (cb) => listen(connListeners, cb) },
      caller: { get: () => role, subscribe: (cb) => listen(roleListeners, cb) },
    },
    auth: {
      listProviders: async () => providers.map((p) => ({ ...p })),
      async signIn(providerId) {
        const provider = providers.find((p) => p.id === providerId && p.configured);
        if (!provider) return { failure: "refused" };
        if (outcome !== "signedIn") return { failure: outcome };
        tokenCounter += 1;
        session = createAuthSession(`mock-token-${tokenCounter}-${Math.random().toString(36).slice(2)}`, { name: "Mock User" });
        return session;
      },
      currentSession: () => session,
      signOut: async () => {
        session = null;
      },
      onSessionLost: (cb) => listen(lostListeners, cb),
    },
  };

  // Each method in place, so a `jest.spyOn` over it still calls through to here.
  let requests: string[] = [];
  let held: ReadonlySet<string> = new Set();
  let release: () => void = () => undefined;
  let released = Promise.resolve();
  const methods = api.orchestrator as unknown as Record<string, unknown>;
  for (const [name, method] of Object.entries(methods)) {
    if (typeof method !== "function") continue;
    methods[name] = (...args: unknown[]) => {
      const answer: unknown = method.apply(api.orchestrator, args);
      if (!(answer instanceof Promise)) return answer;
      requests.push(name);
      if (!held.has(name)) return answer;
      // A refusal is held too: it is the caller's once it is released.
      answer.catch(() => undefined);
      return released.then(() => answer);
    };
  }

  const control: MockControl = {
    requestLog: () => {
      const sent = requests;
      requests = [];
      return sent;
    },
    holdRequests: (names) => {
      if (held.size === 0) released = new Promise((resolve) => (release = resolve));
      held = new Set(names);
    },
    releaseRequests: () => {
      held = new Set();
      release();
    },
    pushChange: (c) => pushBatch([c]),
    question: (requestId) => snap.questions?.find((q) => q.request_id === requestId),
    endTranscript: (session) => tell(session, { type: "closed" }),
    seedToolRun: (session) => {
      addEntry(session, "user", "text", "Run the ten checks");
      for (let i = 1; i <= 10; i++) {
        const id = `toolu_mock_run_${i}`;
        if (i < 10) addEntry(session, "assistant", "text", `Check ${i}`);
        addEntry(session, "assistant", "tool_call", `Bash {"command":"check ${i}"}`, id);
        addEntry(session, "user", "tool_result", `check ${i} ok`, id);
      }
    },
    seedWaitingWorker: (unit) => {
      const size = { memory: "2Gi", memory_request: "2Gi", cpu: "2", cpu_request: "2" };
      const larger = { ...size, memory: "4Gi", memory_request: "4Gi" };
      const pod: WorkerPodView = { state: "unreachable", cause: "worker.pod.waiting_for_room", last_size: { stage: "waits", size, waits_for: larger, can_choose: true } };
      const child: ChildRow = { unit, coordinator: "coord-1", project: "remote:github.com/acme-org/app", pod, state: "working", workspace: [], prs: [], ready_to_close: false, last_activity: 0 };
      pushBatch([{ kind: "upsert", entity: { type: "child", value: child } }]);
    },
    seedHistory: (count) => {
      const project = "remote:github.com/acme-org/app";
      const changes: ChangeInput[] = [];
      for (let i = 1; i <= count; i++) {
        const unit = `history-${i}`;
        const number = 10_000 + i;
        const child: ChildRow = { unit, coordinator: "coord-1", project, state: "done", workspace: ["app"], prs: [{ repository: "app", number }], ready_to_close: false, last_activity: i };
        const task: TaskRow = { id: `task-${unit}`, unit, coordinator: "coord-1", project, title: `Finished item ${i}`, phase: "done", phase_since: i, position: i, holds_slot: false };
        const pr: PrRow = { key: `${project}/app#${number}`, coordinator: "coord-1", project, repository: "app", number, state: "merged", ci: "passing", review: "none", units: [unit] };
        changes.push({ kind: "upsert", entity: { type: "child", value: child } }, { kind: "upsert", entity: { type: "task", value: task } }, { kind: "upsert", entity: { type: "pr", value: pr } });
      }
      pushBatch(changes);
    },
    seedLargeDiff: (lines) => {
      largeDiffLines = lines;
    },
    seedLargeMessage: (session, chars) => {
      const part = "## Part\n\nSome **bold** text with `code` and [a link](https://e.x).\n\n- item\n  - sub\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```ts\nconst a = 1;\n```\n\n";
      addEntry(session, "assistant", "text", `${part.repeat(Math.ceil(chars / part.length))}The end of the large reply.`);
    },
    seedToolEdgeCases: (session) => {
      addEntry(session, "user", "text", "Show the edge cases");
      addEntry(session, "assistant", "tool_call", 'Bash {"command":"sleep 600"}', "toolu_mock_edge_running");
      addEntry(session, "user", "tool_result", "orphan output", "toolu_mock_edge_orphan");
      addEntry(session, "assistant", "tool_call", 'Bash {"command":"false"}', "toolu_mock_edge_failed");
      const failed = addEntry(session, "user", "tool_result", "exit status 1", "toolu_mock_edge_failed");
      failed.is_error = true;
      addEntry(session, "assistant", "tool_call", 'Read {"file_path":"/big.log"}', "toolu_mock_edge_cut");
      const cut = addEntry(session, "user", "tool_result", "first lines of the log", "toolu_mock_edge_cut");
      cut.truncated = true;
    },
    reportCommands: (session, commands) => {
      if (!commands) {
        commandLists.delete(session);
        return;
      }
      commandsSeq += 1;
      commandLists.set(session, { seq: commandsSeq, list: commands });
      tell(session, { type: "commands", seq: commandsSeq, commands });
    },
    seedLongTranscript: (session) => {
      addEntry(session, "user", "text", "Start the long job");
      for (let i = 1; i <= LONG_TRANSCRIPT_ENTRIES / 3; i++) {
        const id = `toolu_mock_long_${i}`;
        addEntry(session, "assistant", "text", `Step ${i}`);
        addEntry(session, "assistant", "tool_call", `Bash {"command":"echo ${i}"}`, id);
        addEntry(session, "user", "tool_result", `${i}`, id);
      }
      addEntry(session, "assistant", "text", "Echo: long history");
      const done = addEntry(session, "system", "status", "Done.");
      done.usage = { input_tokens: 1200, output_tokens: 300, cost_usd: 0.0125 };
      done.turn_end = true;
    },
    pushBatch,
    setWorkerSettings: (project, view) => {
      workerTuning.set(project, { ...workersOf(project), ...structuredClone(view) });
      markWorkers(project);
    },
    crossNextAnswer: (changes) => {
      crossing = changes;
    },
    setStateFile: (coordinator, path, content) => {
      areaOf(coordinator).set(path, content);
    },
    setRules: (project, text) => {
      stateRules.set(project, text);
    },
    failStateFiles: (reason) => {
      stateFailure = reason;
    },
    setProposalRoom: (proposal, answer) => {
      proposalRooms.set(proposal, answer);
    },
    failWorkerChanges: (why) => {
      proposalFailure = why;
    },
    startWorker: (coordinator, model) => {
      const view = coordinatorOf(coordinator);
      const { id, changes } = startedSession(view, "worker", {
        model: model === undefined ? (view.choices?.worker_model ?? snap.defaultModels?.worker) : model === "default" ? null : model,
        effort: view.choices?.worker_effort,
      });
      const child: ChildRow = { unit: `w-${id}`, coordinator: view.id, project: view.projects[0]!, session: id, state: "working", last_activity: Math.floor(Date.now() / 1000), prs: [], ready_to_close: false, workspace: [] };
      pushBatch([...changes, { kind: "upsert", entity: { type: "child", value: child } }]);
    },
    setEnvNotice: (daemon, names) => {
      envNotices.set(daemon, [...names]);
    },
    setSessionMemoryState: (session, state) => {
      const found = snap.sessions.find((s) => s.id === session);
      if (!found) return;
      const { lostToOom: _lost, waitingForMemory: _wait, ...rest } = found;
      const value = { ...rest, ...(state.lostToOom ? { lostToOom: true } : {}), ...(state.waitingForMemory ? { waitingForMemory: true } : {}) };
      pushBatch([{ kind: "upsert", entity: { type: "session", value } }]);
    },
    setMemory: (daemon, memory) => {
      if (memory) memories.set(daemon, { ...memory });
      else memories.delete(daemon);
    },
    setProviders: (next) => {
      providers = next.map((p) => ({ ...p }));
    },
    setSignInOutcome: (next) => {
      outcome = next;
    },
    expireSession: () => {
      session = null;
      for (const cb of lostListeners) cb();
    },
    dropConnection: () => lose({ kind: "reconnecting", attempt: connection.kind === "reconnecting" ? connection.attempt + 1 : 1 }),
    goOffline: () => lose({ kind: "offline" }),
    restoreConnection: () => setConnection({ kind: "connected" }),
    setRole: (next) => {
      role = next;
      for (const cb of [...roleListeners]) cb(next);
    },
    markReviewSent: (location) => sendDrafts(location),
    requestConfirmation: (confirmation) => {
      confirmationId += 1;
      confirmations = [...confirmations, { expiresInMs: 60_000, selfTargeted: false, retained: false, ...confirmation, id: confirmationId }];
      publishConfirmations();
      return confirmationId;
    },
    confirmationAnswers: () => [...answeredConfirmations],
    setPlanUsage: (daemon, usage) => {
      if (usage) planUsage.set(daemon, usage);
      else planUsage.delete(daemon);
    },
    setOwner: (owner) => {
      isOwner = owner;
    },
    setReviewRequired: (prs) => {
      reviewRequired.clear();
      prs.forEach((key) => reviewRequired.add(key));
    },
    setTaskPlan: (task, plan) => {
      taskPlans.set(task, plan);
    },
    setTaskSteps: (task, steps) => {
      taskSteps.set(task, steps);
    },
    setProjectFlow: (project, flow) => {
      projectFlows.set(project, flow);
    },
    setProvisionerKinds: (kinds) => {
      provisionerKinds = kinds.map((k) => ({ ...k }));
    },
    failProvisionStart: (failure) => {
      provisionFailure = failure;
    },
    setProvisionedSessions: (daemon, sessions) => {
      provisionedSessions.set(daemon, [...sessions]);
    },
    setInterruptedTasks: (tasks) => {
      interruptedTasks = tasks.map((t) => ({ ...t }));
    },
    setHeldTokens: (daemon, tokens) => {
      if (tokens) heldTokens.set(daemon, tokens);
      else heldTokens.delete(daemon);
    },
    failSettingsSave: (fail) => {
      settingsFailure = fail;
    },
    dropConnectionRateLimited: () => setConnection({ kind: "reconnecting", attempt: 1, rateLimited: true }),
    goingAway: () => {
      setConnection({ kind: "reconnecting", attempt: 1, rollout: true });
      setTimeout(() => setConnection({ kind: "connected" }), 300);
    },
    addPrompts: (session, texts) => {
      const entries = texts.map((text) => addEntry(session, "user", "text", text));
      queueMicrotask(() => tell(session, { type: "entries", entries }));
    },
    clearTranscript: (session) => {
      transcripts.set(session, []);
    },
    setSessionInput: (session, input) => setInput(session, input),
    ignoreStops: () => {
      stopsIgnored = true;
    },
    askPermission: (session, { tool, input, cutAt }) => {
      const id = nextPrompt++;
      const prompt: PermissionPrompt = { id, tool_name: tool, input_preview: input.slice(0, cutAt), input_truncated: input.length > cutAt, ask: { kind: "tool" } };
      wholeInputs.set(id, input);
      prompts.set(session, [...(prompts.get(session) ?? []), prompt]);
      tell(session, { type: "permission_requested", prompt });
      return id;
    },
    resolvePermission: (session, prompt, resolution) => {
      prompts.set(session, (prompts.get(session) ?? []).filter((p) => p.id !== prompt));
      tell(session, { type: "permission_resolved", prompt, resolution });
    },
    refuseNextPrompt: () => {
      promptRefused = true;
    },
    rateLimitNext: () => {
      rateLimited = true;
    },
    holdTerminalOpen: () => {
      heldOpens ??= [];
    },
    releaseTerminalOpen: (outcome) => {
      const held = heldOpens ?? [];
      heldOpens = null;
      for (const h of held) (outcome === "open" ? h.open : h.refuse)();
    },
    storePromptTemplate: (daemon, text) => {
      settings.set(daemon, { ...settingsOf(daemon), defaultPromptTemplate: text });
    },
    finishClone: (project, reason) => {
      const p = snap.projects.find((x) => x.id === project);
      if (!p?.clone) return;
      const { clone, ...ready } = p;
      if (reason) {
        pushBatch([{ kind: "upsert", entity: { type: "project", value: { ...ready, clone: { state: "failed", repo: clone.repo, reason } } } }]);
        return;
      }
      pushBatch([
        { kind: "upsert", entity: { type: "project", value: ready } },
        { kind: "upsert", entity: { type: "location", value: { id: toLocationId(`${project}-root`), projectId: project, name: ready.name, branch: "main", isDefault: true } } },
      ]);
    },
  };
  return { api, control };
}
export { buildFixture } from "./fixture";

/** The daemon's rules for one edit of a location's comments (W1-W5, W14): a refused edit throws `refused` and changes nothing. */
function applyReviewEdit(comments: ReviewComment[], edit: ReviewEdit, nextId: () => string): ReviewComment[] {
  const invalid = () => new ApiError("refused", "invalid_input");
  const refused = () => new ApiError("refused", "refused");
  const scoped = (pr: number | undefined) => {
    if (pr === 0) throw invalid();
    return pr;
  };
  const find = (id: string) => {
    const found = comments.find((c) => c.id === id);
    if (!found) throw new ApiError("refused", "not_found");
    return found;
  };
  const inScope = (c: ReviewComment, pr: number | undefined) => c.pr === pr;
  switch (edit.kind) {
    case "add": {
      const text = edit.text.trim();
      const bad = edit.path === "" || edit.path.startsWith("/") || edit.path.split("/").includes("..");
      if (text === "" || bad || edit.start < 1 || edit.end < edit.start || edit.quote.length !== edit.end - edit.start + 1) throw invalid();
      if (edit.pr && (edit.pr.number < 1 || edit.pr.headBranch === "" || !/^([0-9a-f]{40}|[0-9a-f]{64})$/i.test(edit.pr.headCommit))) throw invalid();
      const comment: ReviewComment = { id: nextId(), path: edit.path, side: edit.side, start: edit.start, end: edit.end, quote: [...edit.quote], text, status: "draft" };
      if (edit.pr) comment.pr = edit.pr.number;
      return [...comments, comment];
    }
    case "set_text": {
      const text = edit.text.trim();
      if (text === "") throw invalid();
      if (find(edit.id).status !== "draft") throw refused();
      return comments.map((c) => (c.id === edit.id ? { ...c, text } : c));
    }
    case "delete":
      if (find(edit.id).status !== "draft") throw refused();
      return comments.filter((c) => c.id !== edit.id);
    case "clear_sent": {
      const pr = scoped(edit.pr);
      return comments.filter((c) => c.status === "draft" || !inScope(c, pr));
    }
    case "discard_pending": {
      const pr = scoped(edit.pr);
      return comments.filter((c) => c.status !== "draft" || !inScope(c, pr));
    }
    case "mark": {
      const note = edit.note.trim();
      if (edit.outcome === "answered" && note === "") throw invalid();
      if (find(edit.id).status !== "sent") throw refused();
      return comments.map((c) => (c.id === edit.id ? { ...c, status: edit.outcome, ...(note === "" ? {} : { reply: note }) } : c));
    }
  }
}
