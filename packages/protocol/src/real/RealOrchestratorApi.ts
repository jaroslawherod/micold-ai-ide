// The orchestrator API over `/api/ws` (#1732, contracts/ws-protocol.md). It owns the wire protocol:
// one `subscribe` per connection (a resume from `{epoch, seq}` after a drop, a fresh snapshot after
// `resync_needed`), a ping every 20 s with a 40 s silence deadline, and the connection state the
// banner shows, with the backoff the `ConnectionManager` uses. The position (`epoch`, `lastSeq`) lives
// in memory only (FR-016). The browser is reached through `Transport` and time through `Clock`.
import {
  ApiError,
  callerRoleOf,
  type ApiErrorCode,
  type BranchRow,
  type ChildRow,
  type CoordinatorRemoveResult, type CoordinatorSaveResult, type CoordinatorSettingChange, type TaskSaveResult, type TaskSettingChange, type ApprovalChange, type ApprovalConfirmation, type ApprovalPreview,
  type WorkerDiscardResult,
  type TaskPlan, type TaskSteps, type ProjectFlow, type Period, type TokenSubject, type TokenUseView, type TokenRule, type MarkState,
  type AutoFix, type DecidedHead, type TaskDecision, type TaskFeedback, type TaskRow, type FirstRoom,
  type PrRow,
  type CoordinatorChoicesWire,
  type DefaultModelRole, CoordinatorRow,
  type ProposalAnswer,
  type ProposalOutcome, type RoomAnswer,
  type QuestionAnswer,
  type QuestionRow,
  type RevertOutcome,
  type AreaFile,
  type StateFileContent,
  type StateFileWrite,
  type ImplementationRules,
  type WorkerSettingsView,
  type CoordinatorView,
  type ProjectWarning,
  type PendingConfirmation,
  type ChangeList,
  type PrChangeList,
  type PrFileDiff,
  type ChangedFile,
  type DiffLine,
  type FileDiff,
  type ReviewComment,
  type ReviewEdit,
  type ReviewEntry,
  type ReviewMark,
  type Clock,
  type ConnectionOptions,
  type CertState,
  type ClaudeStateReport,
  type DaemonDetail,
  type EnrollmentToken,
  type KindSettings,
  type ProvisionRemoveResult,
  type ProvisionSaveResult,
  type ProvisionStopResult,
  type ProvisionedSummary,
  type ProvisionerKind,
  type StartAttempt,
  type EnrollmentTokenCreated,
  type EnrollmentTokenRequest,
  type InviteCreated,
  type InviteRequest,
  type UserRole,
  type CallerRole,
  type UserSummary,
  type EnrollmentTokenState,
  type DaemonSettings,
  type DaemonStartup,
  type DaemonEnvAllowlist,
  type DaemonStartupScript,
  type StartupScript,
  type PlanUsage,
  type StartupRun,
  type GithubTokensState,
  type HeldTokenEntry,
  type InterruptedTaskEntry,
  type GithubTokenEntry,
  type UpstreamAuth,
  type UpstreamEntry,
  type UpstreamInput,
  type UpstreamPatch,
  type RegistryPatch,
  type RegistryProjectEntry,
  type ProjectJiraSettings,
  type GithubTokenRemoval,
  type LabelType,
  type SettingsChange,
  type Handle,
  type IssueListing,
  type LocationRef,
  type LocationReviewRow,
  type NewSessionKind,
  GOING_AWAY_CLOSE,
  GOING_AWAY_JITTER_MS,
  RATE_LIMITED_CLOSE,
  type OrchestratorApi,
  type PermissionChoice,
  type PromptImage,
  type QueuedEdit,
  type TakenMessage,
  type ReviewReading,
  type TicketListing,
  type TicketRow,
  type SessionRef,
  type TranscriptOptions,
  type TerminalEvent,
  type TerminalHandle,
  type TerminalPosition,
  type TerminalRef,
  type SetupEvent,
  type SetupHandle,
  type SetupRun,
  type ReportedModel,
  type TranscriptEvent,
  type TranscriptHandle,
  type Transport,
  type Unsubscribe,
  type WorktreeSource,
} from "../api";
import { DEFAULT_MAX_ATTEMPTS, retryDelay } from "../connection/backoff";
import type * as Wire from "../generated/client-api";
import { applyChanges } from "../order";
import { decodeBase64, encodeBase64 } from "../terminalBytes";
import { daemonId, locationId, projectId, sessionId, type PermissionMode, type Change, type ConnectionState, type DaemonId, type DefaultModels, type LocationId, type ProjectId, type SessionId, type Snapshot } from "../types";
import { changeFromWire, diffFromWire, snapshotFromWire } from "../wire";

export interface RealOptions extends ConnectionOptions {
  /** Ping interval; 20 s (R7). */
  pingMs: number;
  /** Silence after which the connection is dead; 40 s (R7). */
  deadMs: number;
  /**
   * The access token of the signed-in session (#1733, FR-002). When given, the socket is opened
   * only once it returns a token, and its first frame, before anything else, is
   * `{type:"auth", token}`; it is read again at every reconnect, so a refreshed token is used.
   * Without it no `auth` frame is sent (a test double of the server).
   */
  accessToken?: () => string | undefined;
}

export const REAL_DEFAULTS: Omit<RealOptions, "random"> = {
  baseMs: 500,
  maxMs: 15_000,
  requestTimeoutMs: 10_000,
  maxAttempts: DEFAULT_MAX_ATTEMPTS,
  pingMs: 20_000,
  deadMs: 40_000,
};

const MAX_TRACKED_TERMINAL_REQUESTS = 1024;
/** `add_project` runs two daemon steps of 30 s each (contracts/projects-ws.md). */
const ADD_PROJECT_TIMEOUT_MS = 70_000;
/** `create_worktree` has 5 minutes on the server (setup scripts, submodules); wait a little longer. */
const CREATE_WORKTREE_TIMEOUT_MS = 310_000;
/** A message taken back comes with its pictures: 30 s on the orchestrator; wait a little longer. */
const TAKE_QUEUED_TIMEOUT_MS = 35_000;
/** GitHub reads have 30 s on the orchestrator (contracts/projects-ws.md); wait a little longer. */
const GITHUB_READ_TIMEOUT_MS = 35_000;

/** A project's flow is read from GitHub within 10 s on the orchestrator (#3061); wait a little longer. */
const PROJECT_FLOW_TIMEOUT_MS = 15_000;
/** How many flows are asked for at once: the orchestrator reads that many, and one asked beside them spends its 10 s waiting (#3061, SC-008). */
const PROJECT_FLOWS_AT_ONCE = 2;

/** One open terminal stream's listeners. */
interface TerminalStream {
  session: string;
  listeners: Set<(e: TerminalEvent) => void>;
}

/** One open transcript's listeners (#2061 M3b). */
interface TranscriptStream {
  session: string;
  daemon: string;
  /** Whether it shows raw entries (#2061 T266): as asked until the open's answer says (an older
   * orchestrator ignores `raw` and says nothing); pushes and resets of a relay with the other value
   * are an earlier open's. */
  raw: boolean;
  listeners: Set<(e: TranscriptEvent) => void>;
}

/** One open setup follow's listeners (#2061 M6a2). */
interface SetupStream {
  location: string;
  listeners: Set<(e: SetupEvent) => void>;
}

interface Pending {
  resolve(message: Wire.ServerMessage): void;
  reject(err: ApiError): void;
  timer: Handle;
}

/** A run as the wire names it, in the client's words. */
function setupRun(run: Wire.SetupRunView | null | undefined): SetupRun | null {
  if (!run) return null;
  return {
    id: run.id,
    command: run.command,
    state: run.state,
    ...(run.reason ? { reason: run.reason } : {}),
    startedAt: run.started_at,
    ...(run.ended_at != null ? { endedAt: run.ended_at } : {}),
    outputLines: run.output_lines,
  };
}

export class RealOrchestratorApi implements OrchestratorApi {
  private state: ConnectionState = { kind: "connecting" };
  private started = false;
  /** Started, but no access token yet: the socket opens when `authenticated()` is called. */
  private awaitingToken = false;
  private stateListeners = new Set<(s: ConnectionState) => void>();
  /** Unknown until `auth_ok`; kept across a reconnect until the next one (#1736 R3). */
  private role: CallerRole = "unknown";
  private roleListeners = new Set<(role: CallerRole) => void>();
  private batchListeners = new Set<{ since: number; cb: (changes: Change[]) => void }>();
  private snapshotListeners = new Set<(s: Snapshot) => void>();
  private confirmationListeners = new Set<(items: PendingConfirmation[]) => void>();
  private confirmations: PendingConfirmation[] = [];
  private waiters: { resolve(s: Snapshot): void; reject(e: ApiError): void }[] = [];
  private pending = new Map<number, Pending>();
  private flowsAsked = 0;
  private flowsWaiting: (() => void)[] = [];
  /** Open terminal streams by session id; one per session per socket. */
  private terminals = new Map<string, TerminalStream>();
  /** Fire-and-forget request ids whose refusal goes to a terminal stream. */
  private terminalRequests = new Map<number, TerminalStream>();
  /** Open transcripts by session id; one per session per socket. */
  private transcripts = new Map<string, TranscriptStream>();
  /** `open_transcript` request ids, for their refusal. */
  private transcriptRequests = new Map<number, TranscriptStream>();
  /** Open setup follows by location id; one per location per socket. */
  private setups = new Map<string, SetupStream>();
  /** `open_setup` request ids, for their refusal. */
  private setupRequests = new Map<number, SetupStream>();
  private snapshot: Snapshot | null = null;
  private epoch: number | null = null;
  private lastSeq = 0;
  private nextId = 1;
  private attempt = 0;
  /** A `going_away` frame arrived on the open socket: its close is a rollout, whatever the code. */
  private goingAway = false;
  private lastRx = 0;
  private retryTimer: Handle | undefined;
  private pingTimer: Handle | undefined;
  private readonly options: RealOptions;

  constructor(
    private readonly transport: Transport,
    private readonly clock: Clock,
    options: Partial<RealOptions> = {},
  ) {
    this.options = { ...REAL_DEFAULTS, random: Math.random, ...options };
    transport.onOpen(() => this.handleOpen());
    transport.onClose((info) => this.handleClose(info.fatal === true, info.code === RATE_LIMITED_CLOSE, info.code === GOING_AWAY_CLOSE));
    transport.onMessage((raw) => this.handleMessage(raw));
    transport.onVisible?.(() => this.handleVisible());
  }

  readonly connection = {
    get: (): ConnectionState => this.state,
    subscribe: (cb: (s: ConnectionState) => void): Unsubscribe => {
      this.stateListeners.add(cb);
      return () => this.stateListeners.delete(cb);
    },
  };

  readonly caller = {
    get: (): CallerRole => this.role,
    subscribe: (cb: (role: CallerRole) => void): Unsubscribe => {
      this.roleListeners.add(cb);
      return () => this.roleListeners.delete(cb);
    },
  };

  /** Opens the connection; idempotent. The first read or subscription calls it. */
  start(): void {
    if (this.started) return;
    this.started = true;
    this.setState({ kind: "connecting" });
    this.openTransport();
  }

  /**
   * The sign-in produced a token: a connection that waited for it opens now, and an open one is
   * told the renewed token so the server moves the expiry it closes the socket at (a renewal is
   * the same `auth` frame; without it the socket would close at the old token's expiry).
   */
  authenticated(): void {
    if (!this.started) return;
    if (this.awaitingToken) {
      this.openTransport();
      return;
    }
    const token = this.options.accessToken?.();
    if (token !== undefined && this.state.kind === "connected") this.transport.send(JSON.stringify({ type: "auth", token }));
  }

  /**
   * The session ended (sign-out, or a refresh the server refused): the socket closes and waits for
   * the next sign-in, which opens it again and resumes nothing from the old user.
   */
  deauthenticated(): void {
    if (!this.started) return;
    this.cancelTimers();
    this.transport.close();
    this.failAll(false);
    this.disconnectTerminals();
    this.epoch = null;
    this.awaitingToken = true;
    // The next user's role is not this one's: unknown (no changing control) until their auth_ok (FR-002).
    this.setRole("unknown");
    this.setState({ kind: "connecting" });
  }

  /** Opens the socket, or waits for the access token it must send first (FR-002). */
  private openTransport(): void {
    if (this.options.accessToken && this.options.accessToken() === undefined) {
      this.awaitingToken = true;
      return;
    }
    this.awaitingToken = false;
    this.transport.open();
  }

  getSnapshot(): Promise<Snapshot> {
    this.start();
    if (this.snapshot) return Promise.resolve(this.snapshot);
    if (this.state.kind === "offline") return Promise.reject(new ApiError("unavailable"));
    return new Promise((resolve, reject) => this.waiters.push({ resolve, reject }));
  }

  subscribe(sinceSeq: number, onBatch: (changes: Change[]) => void): Unsubscribe {
    this.start();
    const entry = { since: sinceSeq, cb: onBatch };
    this.batchListeners.add(entry);
    return () => this.batchListeners.delete(entry);
  }

  onSnapshot(cb: (snapshot: Snapshot) => void): Unsubscribe {
    this.snapshotListeners.add(cb);
    return () => this.snapshotListeners.delete(cb);
  }

  async readSession(ref: SessionRef, options?: TranscriptOptions): Promise<Wire.ContentEntry[]> {
    this.start();
    const reply = await this.request({ type: "read_session", daemon: ref.daemon, project: ref.project, session: ref.session, ...rawOption(options) });
    if (reply.type !== "session_content") throw new ApiError("internal");
    return reply.entries;
  }

  async listProviders(daemon: DaemonId): Promise<string[]> {
    const reply = await this.request({ type: "list_providers", daemon });
    if (reply.type !== "providers") throw new ApiError("internal");
    return reply.rows;
  }

  async createSession(where: LocationRef, kind: NewSessionKind, options: { structured?: boolean; prompt?: string; permissionMode?: PermissionMode; model?: string } = {}): Promise<SessionId> {
    const body = { type: "create_session", daemon: where.daemon, project: where.project, location: where.location, kind };
    const prompt = options.prompt?.trim() ? { prompt: options.prompt } : {};
    const mode = options.permissionMode ? { permission_mode: options.permissionMode } : {};
    const model = options.model ? { model: options.model } : {};
    // Absent `structured` lets the daemon decide: structured for Claude Code (#2225 FR-003).
    const structured = options.structured === undefined ? {} : { structured: options.structured };
    const reply = await this.request({ ...body, ...structured, ...prompt, ...mode, ...model });
    if (reply.type !== "session_created") throw new ApiError("internal");
    return sessionId(reply.session);
  }

  async endSession(ref: TerminalRef): Promise<void> {
    const reply = await this.request({ type: "end_session", daemon: ref.daemon, session: ref.session });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async restartSession(ref: TerminalRef): Promise<void> {
    const reply = await this.request({ type: "restart_session", daemon: ref.daemon, session: ref.session });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async dismissLostToOom(ref: TerminalRef): Promise<void> {
    const reply = await this.request({ type: "dismiss_lost_to_oom", daemon: ref.daemon, session: ref.session });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async renameSession(ref: TerminalRef, name: string | null): Promise<void> {
    const reply = await this.request({ type: "rename_session", daemon: ref.daemon, session: ref.session, name });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  openTerminal(ref: TerminalRef, from?: TerminalPosition): TerminalHandle {
    this.start();
    const stream: TerminalStream = { session: ref.session, listeners: new Set() };
    const fire = (body: Record<string, unknown>) => {
      if (this.terminals.get(ref.session) !== stream) return;
      this.terminalRequests.set(this.send(body), stream);
      // A refusal answers soon after its request: keep only the recent ids.
      if (this.terminalRequests.size > MAX_TRACKED_TERMINAL_REQUESTS) this.terminalRequests.delete(this.terminalRequests.keys().next().value!);
    };
    if (this.state.kind === "connected") {
      // One stream per session per socket: an older one for this session ends here.
      const replaced = this.terminals.get(ref.session);
      this.terminals.set(ref.session, stream);
      if (replaced) {
        this.dropTerminal(replaced);
        this.emit(replaced, { type: "disconnected" });
      }
      fire(from ? { type: "open_terminal", daemon: ref.daemon, session: ref.session, from } : { type: "open_terminal", daemon: ref.daemon, session: ref.session });
    } else {
      // Not connected: the stream is over before it starts; the caller opens again once connected.
      queueMicrotask(() => this.emit(stream, { type: "disconnected" }));
    }
    return {
      write: (data, serial) => fire({ type: "terminal_input", session: ref.session, serial, data: encodeBase64(data) }),
      resize: (cols, rows) => fire({ type: "terminal_resize", session: ref.session, cols, rows }),
      close: () => {
        if (this.terminals.get(ref.session) !== stream) return;
        this.send({ type: "close_terminal", session: ref.session });
        this.dropTerminal(stream);
      },
      onOutput: (cb) => {
        stream.listeners.add(cb);
        return () => stream.listeners.delete(cb);
      },
    };
  }

  openTranscript(ref: SessionRef, options?: TranscriptOptions): TranscriptHandle {
    this.start();
    const stream: TranscriptStream = { session: ref.session, daemon: ref.daemon, raw: options?.raw === true, listeners: new Set() };
    if (this.state.kind === "connected") {
      // One transcript per session per socket: an older one for this session ends here.
      const replaced = this.transcripts.get(ref.session);
      this.transcripts.set(ref.session, stream);
      if (replaced) {
        this.dropTranscript(replaced);
        emitTo(replaced.listeners, { type: "disconnected" });
      }
      this.transcriptRequests.set(this.send({ type: "open_transcript", daemon: ref.daemon, project: ref.project, session: ref.session, ...rawOption(options), ...windowOption(options) }), stream);
    } else {
      queueMicrotask(() => emitTo(stream.listeners, { type: "disconnected" }));
    }
    return {
      close: () => {
        if (this.transcripts.get(ref.session) !== stream) return;
        this.send({ type: "close_transcript", session: ref.session });
        this.dropTranscript(stream);
      },
      onEvent: (cb) => {
        stream.listeners.add(cb);
        return () => stream.listeners.delete(cb);
      },
    };
  }

  openSetup(where: LocationRef): SetupHandle {
    this.start();
    const stream: SetupStream = { location: where.location, listeners: new Set() };
    if (this.state.kind === "connected") {
      const replaced = this.setups.get(where.location);
      this.setups.set(where.location, stream);
      if (replaced) {
        this.dropSetup(replaced);
        emitTo(replaced.listeners, { type: "disconnected" });
      }
      this.setupRequests.set(this.send({ type: "open_setup", daemon: where.daemon, project: where.project, location: where.location }), stream);
    } else {
      queueMicrotask(() => emitTo(stream.listeners, { type: "disconnected" }));
    }
    return {
      close: () => {
        if (this.setups.get(where.location) !== stream) return;
        this.send({ type: "close_setup", location: where.location });
        this.dropSetup(stream);
      },
      onEvent: (cb) => {
        stream.listeners.add(cb);
        return () => stream.listeners.delete(cb);
      },
    };
  }

  async getProjectSetup(daemon: DaemonId, project: ProjectId): Promise<string | null> {
    const reply = await this.request({ type: "get_project_setup", daemon, project });
    if (reply.type !== "project_setup") throw new ApiError("internal");
    return reply.command ?? null;
  }

  async setProjectSetup(daemon: DaemonId, project: ProjectId, command: string | null): Promise<string | null> {
    const reply = await this.request(command === null ? { type: "set_project_setup", daemon, project } : { type: "set_project_setup", daemon, project, command });
    if (reply.type !== "project_setup") throw new ApiError("internal");
    return reply.command ?? null;
  }

  async runSetup(where: LocationRef): Promise<void> {
    const reply = await this.request({ type: "run_setup", daemon: where.daemon, project: where.project, location: where.location });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async stopSetup(where: LocationRef): Promise<void> {
    const reply = await this.request({ type: "stop_setup", daemon: where.daemon, project: where.project, location: where.location });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async sendPrompt(ref: TerminalRef, text: string, images: PromptImage[] = []): Promise<void> {
    const reply = await this.request({ type: "send_prompt", daemon: ref.daemon, session: ref.session, text, ...(images.length ? { images } : {}) });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async answerPermission(ref: TerminalRef, prompt: number, choice: PermissionChoice): Promise<void> {
    const reply = await this.request({ type: "answer_permission", daemon: ref.daemon, session: ref.session, prompt, choice });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  stopTurn(ref: TerminalRef, turn: number): Promise<void> {
    return this.drive(ref, { type: "stop_turn", turn });
  }

  stopSession(ref: TerminalRef): Promise<void> {
    return this.drive(ref, { type: "stop_session" });
  }

  editQueued(ref: TerminalRef, entry: number, edit: QueuedEdit): Promise<void> {
    return this.drive(ref, { type: "edit_queued", entry, ...edit });
  }

  removeQueued(ref: TerminalRef, entry: number): Promise<void> {
    return this.drive(ref, { type: "remove_queued", entry });
  }

  releaseQueue(ref: TerminalRef): Promise<void> {
    return this.drive(ref, { type: "release_queue" });
  }

  sendNow(ref: TerminalRef, entries: number[]): Promise<void> {
    return this.drive(ref, { type: "send_now", entries });
  }

  interruptAndSend(ref: TerminalRef, turn: number, entry: number): Promise<void> {
    return this.drive(ref, { type: "interrupt_and_send", turn, entry });
  }

  async takeQueued(ref: TerminalRef, entry: number): Promise<TakenMessage> {
    const reply = await this.request({ type: "take_queued", daemon: ref.daemon, session: ref.session, entry }, TAKE_QUEUED_TIMEOUT_MS);
    if (reply.type !== "queued_taken") throw new ApiError("internal");
    return { text: reply.text, images: reply.images };
  }

  async readPermissionInput(ref: TerminalRef, prompt: number): Promise<string> {
    const reply = await this.request({ type: "read_permission_input", daemon: ref.daemon, session: ref.session, prompt });
    if (reply.type !== "permission_input") throw new ApiError("internal");
    return reply.text;
  }

  /** One request about a session that is answered `ok`. */
  private async drive(ref: TerminalRef, body: { type: string } & Record<string, unknown>): Promise<void> {
    const reply = await this.request({ ...body, daemon: ref.daemon, session: ref.session });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  onConfirmations(cb: (items: PendingConfirmation[]) => void): Unsubscribe {
    this.start();
    this.confirmationListeners.add(cb);
    if (this.confirmations.length) cb(this.confirmations);
    return () => this.confirmationListeners.delete(cb);
  }

  async answerConfirmation(daemon: DaemonId, id: number, allow: boolean): Promise<void> {
    const reply = await this.request({ type: "answer_confirmation", daemon, prompt: id, allow });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  private setConfirmations(items: PendingConfirmation[]): void {
    this.confirmations = items;
    for (const cb of [...this.confirmationListeners]) cb(items);
  }

  async setPermissionMode(ref: TerminalRef, mode: PermissionMode): Promise<void> {
    const reply = await this.request({ type: "set_permission_mode", daemon: ref.daemon, session: ref.session, mode });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async setEffort(ref: TerminalRef, effort: string | null): Promise<void> {
    const request = effort === null ? { type: "set_effort" as const, daemon: ref.daemon, session: ref.session } : { type: "set_effort" as const, daemon: ref.daemon, session: ref.session, effort };
    const reply = await this.request(request);
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async setModel(ref: TerminalRef, model: string | null): Promise<void> {
    const request = model === null ? { type: "set_model" as const, daemon: ref.daemon, session: ref.session } : { type: "set_model" as const, daemon: ref.daemon, session: ref.session, model };
    const reply = await this.request(request);
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async reportView(ref: TerminalRef | null): Promise<void> {
    const reply = await this.request(ref ? { type: "report_view", daemon: ref.daemon, session: ref.session } : { type: "report_view" });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async addProject(daemon: DaemonId, path: string): Promise<void> {
    const reply = await this.request({ type: "add_project", daemon, path }, ADD_PROJECT_TIMEOUT_MS);
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async addProjectByUrl(daemon: DaemonId, url: string): Promise<ProjectId> {
    const reply = await this.request({ type: "add_project", daemon, url }, ADD_PROJECT_TIMEOUT_MS);
    if (reply.type !== "project_added") throw new ApiError("internal");
    return projectId(reply.project);
  }

  async listDaemonDetails(): Promise<DaemonDetail[]> {
    const reply = await this.request({ type: "list_daemon_details" });
    if (reply.type !== "daemon_details") throw new ApiError("internal");
    return reply.rows.map((r) => ({
      id: daemonId(r.id),
      name: r.name,
      status: r.status === "needs_update" ? "needs-update" : r.status,
      kind: r.kind,
      protocolVersion: r.protocol_version,
      ...(r.last_seen > 0 ? { lastSeen: r.last_seen } : {}),
      capabilities: r.capabilities,
      ...(r.cert ? { cert: { state: r.cert.state as CertState, ...(r.cert.expires_at != null ? { expiresAt: r.cert.expires_at } : {}) } } : {}),
      ...(r.env_notice?.length ? { envNotice: [...r.env_notice] } : {}),
      ...(r.memory ? { memory: r.memory } : {}),
      ...(r.claude_state ? { claudeState: r.claude_state } : {}),
    }));
  }

  async createEnrollmentToken(request: EnrollmentTokenRequest = {}): Promise<EnrollmentTokenCreated> {
    const reply = await this.request({
      type: "create_enrollment_token",
      ...(request.ttlSeconds !== undefined ? { ttl_seconds: request.ttlSeconds } : {}),
      ...(request.label !== undefined ? { label: request.label } : {}),
      ...(request.boundDaemonId !== undefined ? { bound_daemon_id: request.boundDaemonId } : {}),
    });
    if (reply.type !== "enrollment_token_created") throw new ApiError("internal");
    return {
      tokenId: reply.token_id,
      token: reply.token,
      expiresAt: reply.expires_at,
      url: reply.url,
      enrollUrl: reply.enroll_url,
      caSha256: reply.ca_sha256,
      command: reply.command,
      configLine: reply.config_line,
    };
  }

  async listEnrollmentTokens(): Promise<EnrollmentToken[]> {
    const reply = await this.request({ type: "list_enrollment_tokens" });
    if (reply.type !== "enrollment_tokens") throw new ApiError("internal");
    return reply.tokens.map((t) => ({
      tokenId: t.token_id,
      state: t.state as EnrollmentTokenState,
      ...(t.created_by != null ? { createdBy: t.created_by } : {}),
      createdAt: t.created_at,
      expiresAt: t.expires_at,
      ...(t.label != null ? { label: t.label } : {}),
      ...(t.used_by_daemon != null ? { usedByDaemon: daemonId(t.used_by_daemon) } : {}),
    }));
  }

  async revokeEnrollmentToken(tokenId: string): Promise<void> {
    const reply = await this.request({ type: "revoke_enrollment_token", token_id: tokenId });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async listUsers(): Promise<UserSummary[]> {
    const reply = await this.request({ type: "list_users" });
    if (reply.type !== "users") throw new ApiError("internal");
    return reply.rows.map((u) => ({
      id: u.id,
      name: u.name,
      role: u.role,
      createdAt: u.created_at,
      identities: u.identities.map((i) => ({
        provider: i.provider,
        ...(i.email != null ? { email: i.email } : {}),
        verified: i.verified,
        ...(i.subject != null ? { subject: i.subject } : {}),
      })),
    }));
  }

  async listProvisioners(): Promise<ProvisionerKind[]> {
    const reply = await this.request({ type: "list_provisioners" });
    if (reply.type !== "provisioners") throw new ApiError("internal");
    return reply.kinds;
  }

  async listProvisionedDaemons(): Promise<ProvisionedSummary[]> {
    const reply = await this.request({ type: "list_provisioned_daemons" });
    if (reply.type !== "provisioned_daemons") throw new ApiError("internal");
    return reply.rows;
  }

  async addProvisionedDaemon(name: string, settings: KindSettings): Promise<ProvisionSaveResult> {
    return saveResult(await this.request({ type: "add_provisioned_daemon", name, settings }));
  }

  async editProvisionedDaemon(daemon: string, settings: KindSettings): Promise<ProvisionSaveResult> {
    return saveResult(await this.request({ type: "edit_provisioned_daemon", daemon, settings }));
  }

  async startProvisionedDaemon(daemon: string): Promise<void> {
    const reply = await this.request({ type: "start_provisioned_daemon", daemon });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async stopProvisionedDaemon(daemon: string, confirmSessions?: string[]): Promise<ProvisionStopResult> {
    const reply = await this.request({ type: "stop_provisioned_daemon", daemon, ...(confirmSessions ? { confirm_sessions: confirmSessions } : {}) });
    if (reply.type === "ok") return { outcome: "stopped" };
    if (reply.type === "confirmation_required") return { outcome: "confirmation_required", sessions: reply.sessions ?? [] };
    throw new ApiError("internal");
  }

  async removeProvisionedDaemon(daemon: string, confirm?: boolean): Promise<ProvisionRemoveResult> {
    const reply = await this.request({ type: "remove_provisioned_daemon", daemon, ...(confirm !== undefined ? { confirm } : {}) });
    if (reply.type === "removed") return { outcome: "removed", leftovers: reply.leftovers };
    if (reply.type === "confirmation_required") return { outcome: "confirmation_required", willDelete: reply.will_delete ?? [], ...(reply.unsaved ? { unsaved: reply.unsaved } : {}) };
    throw new ApiError("internal");
  }

  async getStartAttempt(daemon: string): Promise<StartAttempt> {
    const reply = await this.request({ type: "get_start_attempt", daemon });
    if (reply.type !== "start_attempt") throw new ApiError("internal");
    return {
      steps: reply.steps.map((s) => ({ step: s.step, done: s.done, elapsedMs: s.elapsed_ms })),
      ...(reply.failure ? { failure: { step: reply.failure.step, cause: reply.failure.cause, reason: reply.failure.reason, elapsedMs: reply.failure.elapsed_ms } } : {}),
    };
  }

  async replaceProvisionedDaemon(daemon: string): Promise<void> {
    const reply = await this.request({ type: "replace_provisioned_daemon", daemon });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async createInvite(request: InviteRequest): Promise<InviteCreated> {
    const reply = await this.request({
      type: "invite_create",
      role: request.role,
      ...(request.email !== undefined ? { email: request.email } : {}),
      ...(request.ttlSeconds !== undefined ? { ttl_seconds: request.ttlSeconds } : {}),
    });
    if (reply.type !== "invite_created") throw new ApiError("internal");
    return { token: reply.token, expiresAt: reply.expires_at };
  }

  async setUserRole(user: string, role: UserRole): Promise<void> {
    const reply = await this.request({ type: "user_set_role", user, role });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async removeUser(user: string): Promise<void> {
    const reply = await this.request({ type: "user_remove", user });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async unlinkIdentity(provider: string, subject: string): Promise<void> {
    const reply = await this.request({ type: "identity_unlink", provider, subject });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async revokeDaemon(daemon: DaemonId, reason: string): Promise<void> {
    const reply = await this.request({ type: "revoke_daemon", daemon_id: daemon, reason });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async forgetDaemon(daemon: DaemonId): Promise<void> {
    const reply = await this.request({ type: "forget_daemon", daemon });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async reconnectDaemon(daemon: DaemonId): Promise<void> {
    const reply = await this.request({ type: "reconnect_daemon", daemon });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async dismissEnvNotice(daemon: DaemonId): Promise<void> {
    const reply = await this.request({ type: "dismiss_env_notice", daemon });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async getDaemonEnvAllowlist(daemon: DaemonId): Promise<DaemonEnvAllowlist> {
    return envAllowlistFromWire(await this.request({ type: "get_daemon_env_allowlist", daemon }));
  }

  async setDaemonEnvAllowlist(daemon: DaemonId, names: string[]): Promise<DaemonEnvAllowlist> {
    return envAllowlistFromWire(await this.request({ type: "set_daemon_env_allowlist", daemon, names }));
  }

  async forgetProject(daemon: DaemonId, project: ProjectId): Promise<void> {
    const reply = await this.request({ type: "forget_project", daemon, project });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async listBranches(daemon: DaemonId, project: ProjectId): Promise<BranchRow[]> {
    const reply = await this.request({ type: "list_branches", daemon, project });
    if (reply.type !== "branches") throw new ApiError("internal");
    return reply.rows.map((r) => (r.remote ? { name: r.name, remote: r.remote, blocked: r.blocked } : { name: r.name, blocked: r.blocked }));
  }

  async createWorktree(daemon: DaemonId, project: ProjectId, branch: string, from: WorktreeSource): Promise<LocationId> {
    const reply = await this.request({ type: "create_worktree", daemon, project, branch, from }, CREATE_WORKTREE_TIMEOUT_MS);
    if (reply.type !== "worktree_created") throw new ApiError("internal");
    return locationId(reply.location);
  }

  async listIssues(daemon: DaemonId, project: ProjectId, search?: string): Promise<IssueListing> {
    const ask = search?.trim() ? { type: "list_issues", daemon, project, search: search.trim() } : { type: "list_issues", daemon, project };
    const reply = await this.request(ask, GITHUB_READ_TIMEOUT_MS);
    if (reply.type !== "issues") throw new ApiError("internal");
    return {
      issues: reply.issues.map((i) => ({ number: i.number, title: i.title, labels: [...i.labels], author: i.author, updatedAt: i.updated_at, ...(i.body ? { body: i.body } : {}) })),
      totalOpen: reply.total_open,
      complete: reply.complete,
    };
  }

  async listTickets(daemon: DaemonId, project: ProjectId, search?: string): Promise<TicketListing> {
    const ask = search?.trim() ? { type: "list_tickets", daemon, project, search: search.trim() } : { type: "list_tickets", daemon, project };
    // Jira reads have 30 s on the daemon, as GitHub's do.
    const reply = await this.request(ask, GITHUB_READ_TIMEOUT_MS);
    if (reply.type !== "tickets") throw new ApiError("internal");
    return {
      tickets: reply.tickets.map((r) => {
        const row: TicketRow = { key: r.key, number: r.number, title: r.title, labels: [...r.labels], author: r.author, updatedAt: r.updated_at };
        if (r.type_name) row.typeName = r.type_name;
        return row;
      }),
      totalOpen: reply.total_open,
      complete: reply.complete,
    };
  }

  async reviewStatus(daemon: DaemonId, project: ProjectId): Promise<ReviewReading> {
    const reply = await this.request({ type: "review_status", daemon, project }, GITHUB_READ_TIMEOUT_MS);
    if (reply.type !== "review_status") throw new ApiError("internal");
    const rows = new Map<LocationId, LocationReviewRow>();
    for (const r of reply.rows) {
      const row: LocationReviewRow = {};
      const pr = r.pull_request;
      if (pr) row.pullRequest = { number: pr.number, title: pr.title, url: pr.url, state: pr.state, checks: pr.checks, review: pr.review, conflict: pr.conflict };
      if (r.issue) row.issue = { number: r.issue.number, open: r.issue.open };
      rows.set(locationId(r.location), row);
    }
    return { rows, pullRequests: reply.pull_requests, issues: reply.issues };
  }

  async listChanges(daemon: DaemonId, project: ProjectId, location: LocationId): Promise<ChangeList> {
    const reply = await this.request({ type: "list_changes", daemon, project, location }, GITHUB_READ_TIMEOUT_MS);
    if (reply.type !== "change_list") throw new ApiError("internal");
    const list: ChangeList = {
      base: reply.base,
      files: reply.files.map(changedFile),
      total: reply.total,
      omitted: reply.omitted,
    };
    if (reply.branch != null) list.branch = reply.branch;
    if (reply.ahead != null) list.ahead = reply.ahead;
    if (reply.behind != null) list.behind = reply.behind;
    return list;
  }

  async listPrChanges(daemon: DaemonId, project: ProjectId, pr: number): Promise<PrChangeList> {
    const reply = await this.request({ type: "list_pr_changes", daemon, project, pr }, GITHUB_READ_TIMEOUT_MS);
    if (reply.type !== "pr_change_list") throw new ApiError("internal");
    return { files: reply.files.map(changedFile), total: reply.total, omitted: reply.omitted };
  }

  async getReview(daemon: DaemonId, project: ProjectId, location: LocationId): Promise<ReviewEntry> {
    return this.review({ type: "get_review", daemon, project, location });
  }

  async editReview(daemon: DaemonId, project: ProjectId, location: LocationId, edit: ReviewEdit): Promise<ReviewEntry> {
    // The anchor's keys are the wire's; every other edit is already in the wire's shape.
    const wire = edit.kind === "add" && edit.pr ? { ...edit, pr: { number: edit.pr.number, head_branch: edit.pr.headBranch, head_commit: edit.pr.headCommit } } : edit;
    return this.review({ type: "edit_review", daemon, project, location, edit: wire });
  }

  async setReviewed(daemon: DaemonId, project: ProjectId, location: LocationId, path: string, reviewed: boolean, pr?: number): Promise<ReviewEntry> {
    return this.review({ type: "set_reviewed", daemon, project, location, path, reviewed, ...(pr === undefined ? {} : { pr }) });
  }

  async sendReview(daemon: DaemonId, project: ProjectId, location: LocationId, pr?: number): Promise<ReviewEntry> {
    return this.review({ type: "send_review", daemon, project, location, ...(pr === undefined ? {} : { pr }) });
  }

  private async review(ask: Record<string, unknown>): Promise<ReviewEntry> {
    // A change opens a conversation, stores, then reads back: the daemon may spend as long as `add_project`.
    const reply = await this.request(ask, ask.type === "get_review" ? GITHUB_READ_TIMEOUT_MS : ADD_PROJECT_TIMEOUT_MS);
    if (reply.type !== "review") throw new ApiError("internal");
    return {
      comments: reply.comments.map((c) => {
        const comment: ReviewComment = { id: c.id, path: c.path, side: c.side, start: c.start, end: c.end, quote: c.quote, text: c.text, status: c.status };
        if (c.reply != null) comment.reply = c.reply;
        if (c.pr != null) comment.pr = c.pr;
        return comment;
      }),
      sending: reply.sending,
      marks: reply.marks.map((m) => {
        const mark: ReviewMark = { path: m.path };
        if (m.pr != null) mark.pr = m.pr;
        if (m.current != null) mark.current = m.current;
        return mark;
      }),
    };
  }

  async fileDiff(daemon: DaemonId, project: ProjectId, location: LocationId, file: { path: string; from?: string }, options?: { forceLarge?: boolean }): Promise<FileDiff> {
    const ask: Record<string, unknown> = { type: "file_diff", daemon, project, location, path: file.path };
    if (file.from !== undefined) ask.from = file.from;
    if (options?.forceLarge) ask.force_large = true;
    const reply = await this.request(ask, GITHUB_READ_TIMEOUT_MS);
    if (reply.type !== "file_diff") throw new ApiError("internal");
    return diffFromWire(reply.diff);
  }

  async prFileDiff(daemon: DaemonId, project: ProjectId, location: LocationId, pr: number, path: string, options?: { forceLarge?: boolean }): Promise<PrFileDiff> {
    const ask: Record<string, unknown> = { type: "pr_file_diff", daemon, project, location, pr, path };
    if (options?.forceLarge) ask.force_large = true;
    const reply = await this.request(ask, GITHUB_READ_TIMEOUT_MS);
    if (reply.type !== "pr_file_diff") throw new ApiError("internal");
    const head = reply.pr;
    return { diff: diffFromWire(reply.diff), pr: { number: head.number, title: head.title, headBranch: head.head_branch, state: head.state, headCommit: head.head_commit } };
  }

  async getSettings(daemon: DaemonId): Promise<DaemonSettings> {
    const reply = await this.request({ type: "get_settings", daemon });
    if (reply.type !== "settings") throw new ApiError("internal");
    return settingsFromWire(reply.settings);
  }

  async renderPromptTemplate(daemon: DaemonId, project: ProjectId, location: LocationId, issueTitle?: string, issueBody?: string): Promise<string | null> {
    const body = { type: "render_prompt_template", daemon, project, location } as const;
    const reply = await this.request({ ...body, ...(issueTitle ? { issue_title: issueTitle } : {}), ...(issueBody ? { issue_body: issueBody } : {}) });
    if (reply.type !== "rendered_prompt") throw new ApiError("internal");
    return reply.text ?? null;
  }

  async refreshClaudeState(daemon: DaemonId): Promise<ClaudeStateReport> {
    const reply = await this.request({ type: "refresh_claude_state", daemon });
    if (reply.type !== "claude_state") throw new ApiError("internal");
    return reply.report;
  }

  async getPlanUsage(daemon: DaemonId): Promise<PlanUsage | null> {
    const reply = await this.request({ type: "get_plan_usage", daemon });
    if (reply.type !== "plan_usage") throw new ApiError("internal");
    const usage = reply.usage;
    if (!usage) return null;
    return {
      windows: usage.windows.map((w) => (w.resets_at == null ? { key: w.key, name: w.name, usedTenths: w.used_tenths } : { key: w.key, name: w.name, usedTenths: w.used_tenths, resetsAt: w.resets_at })),
      headline: usage.headline,
      warnPercent: usage.warn_percent,
      obtainedAt: usage.obtained_at,
    };
  }

  async updateSettings(daemon: DaemonId, change: SettingsChange): Promise<DaemonSettings> {
    const ask: Record<string, unknown> = { type: "update_settings", daemon };
    if (change.pullRequests !== undefined) ask.pull_requests = change.pullRequests;
    if (change.githubIssues !== undefined) ask.github_issues = change.githubIssues;
    if (change.jira !== undefined) ask.jira = change.jira;
    if (change.worktreeGuard !== undefined) ask.worktree_guard = change.worktreeGuard;
    if (change.saveTerminalHistory !== undefined) ask.save_terminal_history = change.saveTerminalHistory;
    if (change.defaultPromptTemplate !== undefined) ask.default_prompt_template = change.defaultPromptTemplate;
    if (change.envIncludeEnabled !== undefined) ask.env_include_enabled = change.envIncludeEnabled;
    if (change.envIncludeScriptPath !== undefined) ask.env_include_script_path = change.envIncludeScriptPath;
    if (change.envIncludeTimeoutSecs !== undefined) ask.env_include_timeout_secs = change.envIncludeTimeoutSecs;
    const reply = await this.request(ask);
    if (reply.type !== "settings") throw new ApiError("internal");
    return settingsFromWire(reply.settings);
  }

  async getStartup(daemon: DaemonId): Promise<DaemonStartup> {
    const reply = await this.request({ type: "get_startup", daemon });
    if (reply.type !== "startup") throw new ApiError("internal");
    const s = reply.startup;
    const startup: DaemonStartup = { configured: s.configured, restartNeeded: s.restart_needed };
    if (s.policy != null) startup.policy = s.policy;
    if (s.last != null) {
      const last: StartupRun = { outcome: s.last.outcome, finishedAt: s.last.finished_at, output: s.last.output ?? [] };
      if (s.last.reason != null) last.reason = s.last.reason.detail != null ? { kind: s.last.reason.kind, detail: s.last.reason.detail } : { kind: s.last.reason.kind };
      startup.last = last;
    }
    return startup;
  }

  async getStartupScript(daemon: DaemonId): Promise<DaemonStartupScript> {
    return startupScriptFromWire(await this.request({ type: "get_startup_script", daemon }));
  }

  async setStartupScript(daemon: DaemonId, script: StartupScript | null): Promise<DaemonStartupScript> {
    return startupScriptFromWire(await this.request({ type: "set_startup_script", daemon, script: script && startupScriptToWire(script) }));
  }

  async getJiraToken(daemon: DaemonId, project: ProjectId): Promise<boolean> {
    const reply = await this.request({ type: "get_jira_token", daemon, project });
    if (reply.type !== "jira_token") throw new ApiError("internal");
    return reply.saved;
  }

  async setJiraToken(daemon: DaemonId, project: ProjectId, token: string | null): Promise<boolean> {
    const reply = await this.request({ type: "set_jira_token", daemon, project, token });
    if (reply.type !== "jira_token") throw new ApiError("internal");
    return reply.saved;
  }

  async getGithubTokens(daemon: DaemonId): Promise<GithubTokensState> {
    return this.githubTokens({ type: "get_github_tokens", daemon });
  }

  async setGithubTokensEnabled(daemon: DaemonId, enabled: boolean): Promise<GithubTokensState> {
    return this.githubTokens({ type: "set_github_tokens", daemon, enabled });
  }

  async setGithubToken(daemon: DaemonId, token: string | null): Promise<GithubTokensState> {
    return this.githubTokens({ type: "set_github_token", daemon, token });
  }

  private async githubTokens(ask: Record<string, unknown>): Promise<GithubTokensState> {
    const reply = await this.request(ask);
    if (reply.type !== "github_tokens") throw new ApiError("internal");
    return { enabled: reply.enabled, saved: reply.saved };
  }

  async getHeldTokens(daemon: DaemonId): Promise<HeldTokenEntry[]> {
    const reply = await this.request({ type: "get_held_tokens", daemon });
    if (reply.type !== "held_tokens") throw new ApiError("internal");
    return reply.tokens.map(({ name, project, task }) => ({ name, project, task }));
  }

  async listInterruptedTasks(): Promise<InterruptedTaskEntry[]> {
    const reply = await this.request({ type: "list_interrupted_tasks" });
    if (reply.type !== "interrupted_tasks") throw new ApiError("internal");
    return reply.tasks.map(({ daemon, task, project, dir }) => ({ daemon: daemonId(daemon), task, project, dir }));
  }

  async restartTask(daemon: DaemonId, task: string): Promise<void> {
    const reply = await this.request({ type: "restart_task", daemon, task });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async listGithubTokens(): Promise<GithubTokenEntry[]> {
    return this.tokenList({ type: "list_github_tokens" });
  }

  async addGithubToken(name: string, value: string, owner: string | null): Promise<GithubTokenEntry[]> {
    return this.tokenList({ type: "add_github_token", name, value, ...(owner === null ? {} : { owner }) });
  }

  async replaceGithubToken(token: string, value: string, owner: string | null): Promise<GithubTokenEntry[]> {
    return this.tokenList({ type: "replace_github_token", token, value, ...(owner === null ? {} : { owner }) });
  }

  async removeGithubToken(token: string, confirm: boolean): Promise<GithubTokenRemoval> {
    const reply = await this.request({ type: "remove_github_token", token, confirm });
    if (reply.type === "confirm_required") return { kind: "confirm", projects: [...reply.projects] };
    if (reply.type !== "github_token_list") throw new ApiError("internal");
    return { kind: "removed", tokens: reply.tokens.map(tokenEntry) };
  }

  private async tokenList(ask: Record<string, unknown>): Promise<GithubTokenEntry[]> {
    const reply = await this.request(ask);
    if (reply.type !== "github_token_list") throw new ApiError("internal");
    return reply.tokens.map(tokenEntry);
  }

  async listUpstreamCredentials(): Promise<UpstreamEntry[]> {
    return this.upstreamList({ type: "list_upstream_credentials" });
  }

  async addUpstreamCredential(input: UpstreamInput): Promise<UpstreamEntry[]> {
    return this.upstreamList({ type: "add_upstream_credential", name: input.name, url: input.url, auth: authToWire(input.auth), value: input.value });
  }

  async replaceUpstreamCredential(name: string, patch: UpstreamPatch): Promise<UpstreamEntry[]> {
    return this.upstreamList({
      type: "replace_upstream_credential",
      name,
      ...(patch.value === undefined ? {} : { value: patch.value }),
      ...(patch.url === undefined ? {} : { url: patch.url }),
      ...(patch.auth === undefined ? {} : { auth: authToWire(patch.auth) }),
    });
  }

  async removeUpstreamCredential(name: string): Promise<UpstreamEntry[]> {
    return this.upstreamList({ type: "remove_upstream_credential", name });
  }

  async mapProjectUpstreams(project: string, names: string[]): Promise<UpstreamEntry[]> {
    return this.upstreamList({ type: "map_project_upstreams", project, names });
  }

  private async upstreamList(ask: Record<string, unknown>): Promise<UpstreamEntry[]> {
    const reply = await this.request(ask);
    if (reply.type !== "upstream_credential_list") throw new ApiError("internal");
    return reply.upstreams.map(upstreamEntry);
  }

  async listProjectRegistry(): Promise<RegistryProjectEntry[]> {
    return this.registry({ type: "list_project_registry" });
  }

  async updateProject(project: string, patch: RegistryPatch): Promise<RegistryProjectEntry[]> {
    const wire: Wire.ProjectPatch = {};
    if (patch.token !== undefined) wire.token = patch.token;
    if (patch.repositoryUrl !== undefined) wire.repository_url = patch.repositoryUrl;
    if (patch.defaultBranch !== undefined) wire.default_branch = patch.defaultBranch;
    if (patch.gitIdentity !== undefined) wire.git_identity = patch.gitIdentity;
    if (patch.placements !== undefined) wire.placements = patch.placements.map((p) => ({ daemon: p.daemon, path: p.path }));
    if (patch.envAllowlist !== undefined) wire.env_allowlist = [...patch.envAllowlist];
    if (patch.jira !== undefined) wire.jira = jiraToWire(patch.jira);
    if (patch.defaultPrompt !== undefined) wire.default_prompt = patch.defaultPrompt;
    if (patch.tracker !== undefined) wire.tracker = patch.tracker;
    if (patch.kanban !== undefined) wire.kanban = patch.kanban;
    if (patch.requireApproval !== undefined) wire.require_approval = patch.requireApproval;
    return this.registry({ type: "update_project", project, patch: wire });
  }

  async setProjectJiraToken(project: string, token: string | null): Promise<boolean> {
    const reply = await this.request({ type: "set_project_jira_token", project, token });
    if (reply.type !== "jira_token") throw new ApiError("internal");
    return reply.saved;
  }

  async dismissTrackerNotice(project: string): Promise<void> {
    const reply = await this.request({ type: "dismiss_tracker_notice", project });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async deleteProject(project: string, removeCredentials: string[]): Promise<RegistryProjectEntry[]> {
    return this.registry({ type: "delete_project", project, remove_credentials: [...removeCredentials] });
  }

  async addProjectRepository(project: string, url: string, defaultBranch?: string): Promise<RegistryProjectEntry[]> {
    return this.registry({ type: "add_project_repository", project, url, ...(defaultBranch ? { default_branch: defaultBranch } : {}) });
  }

  async removeProjectRepository(project: string, repository: string): Promise<RegistryProjectEntry[]> {
    return this.registry({ type: "remove_project_repository", project, repository });
  }

  async setProjectHarness(project: string, repository: string): Promise<RegistryProjectEntry[]> {
    return this.registry({ type: "set_project_harness", project, repository });
  }

  async listProjectWarnings(project: string): Promise<ProjectWarning[]> {
    const reply = await this.request({ type: "list_project_warnings", project });
    if (reply.type !== "project_warnings") throw new ApiError("internal");
    return reply.warnings;
  }

  async listCoordinators(): Promise<CoordinatorView[]> {
    const reply = await this.request({ type: "list_coordinators" });
    if (reply.type !== "coordinators") throw new ApiError("internal");
    return reply.coordinators;
  }

  async createCoordinator(name: string, projects: string[], choices?: CoordinatorChoicesWire): Promise<CoordinatorRow> {
    return this.coordinatorRow({ type: "create_coordinator", name, projects: [...projects], ...(choices ? { choices } : {}) });
  }

  async setCoordinatorChoices(coordinator: string, choices: CoordinatorChoicesWire): Promise<CoordinatorRow> {
    return this.coordinatorRow({ type: "set_coordinator_choices", coordinator, choices });
  }

  async setCoordinatorAutoFix(coordinator: string, on: boolean): Promise<CoordinatorRow> {
    return this.coordinatorRow({ type: "set_coordinator_auto_fix", coordinator, on });
  }

  async setDefaultModel(role: DefaultModelRole, model: string | null): Promise<DefaultModels> {
    const reply = await this.request({ type: "set_default_model", role, model: model ?? "default" });
    if (reply.type !== "default_models") throw new ApiError("internal");
    return reply.default_models;
  }

  async setCoordinatorProjects(coordinator: string, projects: string[], confirm?: ApprovalConfirmation): Promise<CoordinatorSaveResult> {
    return this.coordinatorSave({ type: "set_coordinator_projects", coordinator, projects: [...projects], ...(confirm ? { confirm } : {}) });
  }

  async setCoordinatorSetting(coordinator: string, change: CoordinatorSettingChange, confirm?: ApprovalConfirmation): Promise<CoordinatorSaveResult> {
    return this.coordinatorSave({ type: "set_coordinator_setting", coordinator, ...change, ...(confirm ? { confirm } : {}) });
  }

  async setTaskSetting(task: string, change: TaskSettingChange, confirm?: ApprovalConfirmation): Promise<TaskSaveResult> {
    const reply = await this.request({ type: "set_task_setting", task, ...change, ...(confirm ? { confirm } : {}) });
    if (reply.type === "confirmation_outdated") return { outcome: "confirmation_outdated", preview: reply.preview };
    if (reply.type !== "task") throw new ApiError("internal");
    return { outcome: "saved", row: reply.task };
  }

  async previewApproval(change: ApprovalChange): Promise<ApprovalPreview> {
    const reply = await this.request({ type: "preview_approval", change });
    if (reply.type !== "approval_preview") throw new ApiError("internal");
    return reply.preview;
  }

  async startCoordinatorSession(coordinator: string, daemon?: string): Promise<void> {
    return this.coordinatorRuntime({ type: "start_coordinator_session", coordinator, ...(daemon ? { daemon } : {}) });
  }

  async startCoordinator(coordinator: string): Promise<void> {
    return this.coordinatorRuntime({ type: "start_coordinator", coordinator });
  }

  async removeCoordinator(coordinator: string, acceptLoss: string[] = []): Promise<CoordinatorRemoveResult> {
    const reply = await this.request({ type: "remove_coordinator", coordinator, accept_loss: acceptLoss });
    if (reply.type === "coordinator_runtime") return { outcome: "removed" };
    if (reply.type === "loss_confirmation") return { outcome: "loss", workers: reply.workers };
    throw new ApiError("internal");
  }

  async discardWorkerPod(unit: string, seen: string): Promise<WorkerDiscardResult> {
    const reply = await this.request({ type: "discard_worker_pod", unit, seen });
    if (reply.type === "ok") return { outcome: "discarded" };
    if (reply.type === "loss_confirmation") return { outcome: "loss", workers: reply.workers };
    throw new ApiError("internal");
  }

  async continueAtLastSize(unit: string): Promise<void> {
    const reply = await this.request({ type: "continue_at_last_size", unit });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async startWorkerSession(unit: string): Promise<void> {
    const reply = await this.request({ type: "start_worker_session", unit });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async listChildren(coordinator: string): Promise<ChildRow[]> {
    const out: ChildRow[] = [];
    let cursor: string | undefined;
    for (;;) {
      const reply = await this.request({ type: "list_children", coordinator, ...(cursor ? { cursor } : {}) });
      if (reply.type !== "children") throw new ApiError("internal");
      out.push(...reply.children);
      if (!reply.next) return out;
      cursor = reply.next;
    }
  }

  async listQueue(coordinator: string): Promise<TaskRow[]> {
    const reply = await this.request({ type: "list_queue", coordinator });
    if (reply.type !== "queue") throw new ApiError("internal");
    return reply.tasks;
  }

  async listPrs(coordinator: string): Promise<PrRow[]> {
    const reply = await this.request({ type: "list_prs", coordinator });
    if (reply.type !== "prs") throw new ApiError("internal");
    return reply.prs;
  }

  async getTokenUse(subject: TokenSubject, period: Period): Promise<TokenUseView> {
    const reply = await this.request({ type: "get_token_use", subject, period });
    if (reply.type !== "token_use") throw new ApiError("internal");
    return reply.view;
  }

  async markSuggestion(subject: TokenSubject, rule: TokenRule, key: string, state: MarkState): Promise<void> {
    const reply = await this.request({ type: "mark_suggestion", subject, rule, key, state });
    if (reply.type !== "suggestion_marked") throw new ApiError("internal");
  }

  async getTaskPlan(task: string): Promise<TaskPlan> {
    const reply = await this.request({ type: "get_task_plan", task });
    if (reply.type !== "task_plan") throw new ApiError("internal");
    return { body: reply.body, recordedAt: reply.recorded_at };
  }

  async getTaskSteps(task: string): Promise<TaskSteps> {
    const reply = await this.request({ type: "get_task_steps", task });
    if (reply.type !== "task_steps") throw new ApiError("internal");
    return { version: reply.version, steps: reply.steps };
  }

  async getProjectFlow(project: string): Promise<ProjectFlow> {
    // Its turn first: a request's time runs from when it is sent.
    if (this.flowsAsked < PROJECT_FLOWS_AT_ONCE) this.flowsAsked += 1;
    else await new Promise<void>((turn) => this.flowsWaiting.push(turn));
    try {
      const reply = await this.request({ type: "get_project_flow", project }, PROJECT_FLOW_TIMEOUT_MS);
      if (reply.type !== "project_flow") throw new ApiError("internal");
      return reply.flow;
    } finally {
      const next = this.flowsWaiting.shift();
      if (next) next();
      else this.flowsAsked -= 1;
    }
  }

  async reorderQueueTask(task: string, position: number): Promise<TaskRow> {
    return this.taskRow({ type: "reorder_queue_task", task, position });
  }

  async cancelQueueTask(task: string): Promise<TaskRow> {
    return this.taskRow({ type: "cancel_queue_task", task });
  }

  async holdTask(task: string): Promise<TaskRow> {
    return this.taskRow({ type: "hold_task", task });
  }

  async setTaskAutoFix(task: string, value: AutoFix): Promise<TaskRow> {
    return this.taskRow({ type: "set_task_auto_fix", task, value });
  }

  async resumeTask(task: string): Promise<TaskRow> {
    return this.taskRow({ type: "resume_task", task });
  }

  async getFirstRoom(task: string): Promise<FirstRoom> {
    const reply = await this.request({ type: "get_first_room", task });
    if (reply.type !== "first_room") throw new ApiError("internal");
    return reply.room;
  }

  async runTaskFirst(task: string, hold: string[]): Promise<TaskRow> {
    return this.taskRow({ type: "run_task_first", task, hold });
  }

  async clearTaskFirst(task: string): Promise<TaskRow> {
    return this.taskRow({ type: "clear_task_first", task });
  }

  async removeTaskDependency(task: string): Promise<TaskRow> {
    return this.taskRow({ type: "remove_task_dependency", task });
  }

  async decideTask(task: string, decision: TaskDecision, heads: DecidedHead[], note?: string): Promise<TaskRow> {
    return this.taskRow({ type: "decide_task", task, decision, heads, ...(note === undefined ? {} : { note }) });
  }

  async sendTaskFeedback(task: string, { note, requestChanges, withComments, pr, heads }: TaskFeedback): Promise<TaskRow> {
    return this.taskRow({
      type: "send_task_feedback",
      task,
      ...(note === undefined ? {} : { note }),
      ...(requestChanges ? { request_changes: true } : {}),
      ...(withComments ? { with_comments: true } : {}),
      ...(pr === undefined ? {} : { pr }),
      ...(heads?.length ? { heads } : {}),
    });
  }

  async withdrawApproval(task: string): Promise<TaskRow> {
    return this.taskRow({ type: "withdraw_approval", task });
  }

  async retryMerge(task: string): Promise<TaskRow> {
    return this.taskRow({ type: "retry_merge", task });
  }

  private async taskRow(ask: Record<string, unknown>): Promise<TaskRow> {
    const reply = await this.request(ask);
    if (reply.type !== "task") throw new ApiError("internal");
    return reply.task;
  }

  async answerQuestion(requestId: string, answer: QuestionAnswer): Promise<QuestionRow> {
    return this.questionRow({ type: "answer_question", request_id: requestId, ...answer });
  }

  async dismissQuestion(requestId: string): Promise<QuestionRow> {
    return this.questionRow({ type: "dismiss_question", request_id: requestId });
  }

  async answerWorkerProposal(proposal: string, answer: ProposalAnswer, note?: string): Promise<{ outcome: ProposalOutcome; question: QuestionRow }> {
    const reply = await this.request({ type: "answer_worker_proposal", proposal, answer, ...(note === undefined ? {} : { note }) });
    if (reply.type !== "worker_proposal_answered") throw new ApiError("internal");
    return { outcome: reply.outcome, question: reply.question };
  }

  async proposalRoom(proposal: string): Promise<{ answer: RoomAnswer; at: number }> {
    const reply = await this.request({ type: "get_proposal_room", proposal });
    if (reply.type !== "proposal_room") throw new ApiError("internal");
    return { answer: reply.answer, at: reply.at };
  }

  async workerSettings(project: string, before?: string): Promise<WorkerSettingsView> {
    const reply = await this.request({ type: "worker_settings", project, ...(before === undefined ? {} : { before }) });
    if (reply.type !== "worker_settings") throw new ApiError("internal");
    return reply.settings;
  }

  async revertWorkerChange(change: string): Promise<RevertOutcome> {
    const reply = await this.request({ type: "revert_worker_change", change });
    if (reply.type !== "worker_change_reverted") throw new ApiError("internal");
    return reply.outcome;
  }

  async listStateFiles(coordinator: string): Promise<AreaFile[]> {
    const reply = await this.request({ type: "list_state_files", coordinator });
    if (reply.type !== "state_files") throw new ApiError("internal");
    return reply.files;
  }

  async readStateFile(coordinator: string, path: string): Promise<StateFileContent> {
    const reply = await this.request({ type: "read_state_file", coordinator, path });
    if (reply.type !== "state_file") throw new ApiError("internal");
    return { version: reply.version, editable: reply.editable, ...(reply.content === undefined || reply.content === null ? {} : { content: reply.content }) };
  }

  async writeStateFile(coordinator: string, path: string, content: string, base?: string): Promise<StateFileWrite> {
    const reply = await this.request({ type: "write_state_file", coordinator, path, content, ...(base === undefined ? {} : { base }) });
    if (reply.type !== "state_file_written") throw new ApiError("internal");
    return reply.outcome;
  }

  async implementationRules(project: string): Promise<ImplementationRules> {
    const reply = await this.request({ type: "get_implementation_rules", project });
    if (reply.type !== "implementation_rules") throw new ApiError("internal");
    return reply.rules;
  }

  async setImplementationRules(project: string, text: string, base: string): Promise<{ saved: boolean; rules: ImplementationRules }> {
    const reply = await this.request({ type: "set_implementation_rules", project, text, base });
    if (reply.type !== "implementation_rules_saved") throw new ApiError("internal");
    return { saved: reply.saved, rules: reply.rules };
  }

  private async questionRow(ask: Record<string, unknown>): Promise<QuestionRow> {
    const reply = await this.request(ask);
    if (reply.type !== "question") throw new ApiError("internal");
    return reply.question;
  }

  private async coordinatorRow(ask: Record<string, unknown>): Promise<CoordinatorRow> {
    const reply = await this.request(ask);
    if (reply.type !== "coordinator") throw new ApiError("internal");
    return reply.coordinator;
  }

  private async coordinatorSave(ask: Record<string, unknown>): Promise<CoordinatorSaveResult> {
    const reply = await this.request(ask);
    if (reply.type === "confirmation_outdated") return { outcome: "confirmation_outdated", preview: reply.preview };
    if (reply.type !== "coordinator") throw new ApiError("internal");
    return { outcome: "saved", row: reply.coordinator };
  }

  /** A runtime request: its answer is the built runtime view, which can name a pod, so it is dropped; the feed carries the daemon-free state (#2778, FR-007). */
  private async coordinatorRuntime(ask: Record<string, unknown>): Promise<void> {
    const reply = await this.request(ask);
    if (reply.type !== "coordinator_runtime") throw new ApiError("internal");
  }

  private async registry(ask: Record<string, unknown>): Promise<RegistryProjectEntry[]> {
    const reply = await this.request(ask);
    if (reply.type !== "project_registry") throw new ApiError("internal");
    return reply.projects.map(registryEntry);
  }

  async getLabelMapping(daemon: DaemonId): Promise<LabelType[]> {
    const reply = await this.request({ type: "get_label_mapping", daemon });
    if (reply.type !== "label_mapping") throw new ApiError("internal");
    return reply.entries.map((e) => ({ label: e.label, type: e.type }));
  }

  async setLabelMapping(daemon: DaemonId, entries: LabelType[]): Promise<LabelType[]> {
    // The wire types the commit type; the daemon refuses one it does not know (`invalid_mapping`).
    const reply = await this.request({ type: "set_label_mapping", daemon, entries: entries as Wire.LabelTypeEntry[] });
    if (reply.type !== "label_mapping") throw new ApiError("internal");
    return reply.entries.map((e) => ({ label: e.label, type: e.type }));
  }

  /** The user's retry from `offline`. */
  retry(): void {
    if (!this.started || this.state.kind !== "offline") return;
    this.attempt = 0;
    this.setState({ kind: "connecting" });
    this.openTransport();
  }

  stop(): void {
    this.started = false;
    this.cancelTimers();
    this.transport.close();
    this.failAll();
    this.disconnectTerminals();
    this.setRole("unknown");
    this.setState({ kind: "offline" });
  }

  private handleOpen(): void {
    this.goingAway = false;
    this.lastRx = this.clock.now();
    // The first frame signs the socket in; nothing is sent before it (FR-002).
    const token = this.options.accessToken?.();
    if (token !== undefined) this.transport.send(JSON.stringify({ type: "auth", token }));
    const since = this.epoch === null ? undefined : { epoch: this.epoch, seq: this.lastSeq };
    this.send(since ? { type: "subscribe", since } : { type: "subscribe" });
    this.schedulePing();
  }

  private handleClose(fatal: boolean, rateLimited = false, goingAway = false): void {
    this.cancelTimers();
    this.failAll(false);
    this.disconnectTerminals();
    if (fatal) {
      this.goOffline();
      return;
    }
    if (goingAway || this.goingAway) {
      // The orchestrator is rolling out (#1742, FR-007): redial a replica after 0 to 1 s with no
      // backoff and no error state; the attempt count starts over, so a rollout never goes offline.
      this.goingAway = false;
      this.attempt = 1;
      this.setState({ kind: "reconnecting", attempt: 1, rollout: true });
      this.retryTimer = this.clock.setTimeout(() => {
        this.retryTimer = undefined;
        this.openTransport();
      }, this.options.random() * GOING_AWAY_JITTER_MS);
      return;
    }
    this.attempt += 1;
    if (this.attempt > (this.options.maxAttempts ?? DEFAULT_MAX_ATTEMPTS)) {
      this.goOffline();
      return;
    }
    this.setState(rateLimited ? { kind: "reconnecting", attempt: this.attempt, rateLimited: true } : { kind: "reconnecting", attempt: this.attempt });
    this.retryTimer = this.clock.setTimeout(() => {
      this.retryTimer = undefined;
      this.openTransport();
    }, retryDelay(this.attempt, this.options));
  }

  /** Back in the foreground: a connection whose last word is older than a ping interval is suspect (R6). */
  private handleVisible(): void {
    if (!this.started) return;
    if (this.state.kind === "reconnecting") {
      // Waiting out a backoff: shorten the wait, keep the attempt count (the backoff stays honest).
      if (this.retryTimer === undefined) return;
      this.clock.clear(this.retryTimer);
      this.retryTimer = undefined;
      this.openTransport();
      return;
    }
    const stale = this.state.kind === "connected" && this.clock.now() - this.lastRx >= this.options.pingMs;
    if (!stale) return;
    this.cancelTimers();
    this.failAll(false);
    this.disconnectTerminals();
    this.transport.close();
    this.attempt = 1;
    this.setState({ kind: "reconnecting", attempt: 1 });
    this.openTransport();
  }

  private goOffline(): void {
    this.setState({ kind: "offline" });
    this.failAll();
  }

  private schedulePing(): void {
    this.pingTimer = this.clock.setTimeout(() => {
      if (this.clock.now() - this.lastRx >= this.options.deadMs) {
        this.transport.close();
        this.handleClose(false);
        return;
      }
      this.send({ type: "ping" });
      this.schedulePing();
    }, this.options.pingMs);
  }

  private setRole(role: CallerRole): void {
    this.role = role;
    for (const cb of [...this.roleListeners]) cb(role);
  }

  private handleMessage(raw: string): void {
    this.lastRx = this.clock.now();
    let message: Wire.ServerMessage;
    try {
      message = JSON.parse(raw) as Wire.ServerMessage;
    } catch {
      return;
    }
    if (typeof message !== "object" || message === null) return;
    switch (message.type) {
      case "going_away":
        this.goingAway = true;
        return;
      case "auth_ok":
        this.setRole(callerRoleOf(message.user?.role));
        return;
      case "role_changed":
        this.setRole(callerRoleOf(message.role));
        return;
      case "subscribed":
        this.handleSubscribed(message);
        return;
      case "changes":
        this.handleChanges(message.changes);
        return;
      case "resync_needed":
        // Our position is not servable: forget it and ask for a whole snapshot (US2 scenario 2).
        this.epoch = null;
        this.send({ type: "subscribe" });
        return;
      case "terminal_opened":
        this.toTerminal(message.session, { type: "opened", epoch: message.epoch, start: message.start, pos: message.pos });
        return;
      case "terminal_output":
        this.toTerminal(message.session, { type: "output", epoch: message.epoch, pos: message.pos, data: decodeBase64(message.data) });
        return;
      case "terminal_gap":
        this.toTerminal(message.session, { type: "gap", epoch: message.epoch, from: message.from, to: message.to });
        return;
      case "terminal_reset":
        this.toTerminal(message.session, { type: "reset", epoch: message.epoch, pos: message.pos });
        return;
      case "terminal_ended":
        this.toTerminal(message.session, { type: "ended", exitStatus: message.exit_status ?? null });
        return;
      case "transcript_opened": {
        // Only the open still current takes its history: an earlier one's (closed, or replaced
        // with the other `raw`) is numbered for that open.
        const opener = typeof message.id === "number" ? this.transcriptRequests.get(message.id) : undefined;
        if (typeof message.id === "number") this.transcriptRequests.delete(message.id);
        if (typeof message.id === "number" && this.transcripts.get(message.session) !== opener) return;
        const current = this.transcripts.get(message.session);
        if (current) current.raw = message.raw ?? false;
        this.toTranscript(message.session, {
          type: "opened",
          entries: message.entries,
          ...(message.prompts?.length ? { prompts: message.prompts } : {}),
          ...(message.models?.length ? { models: message.models.map(reportedModel) } : {}),
          ...(message.resolved_model ? { resolvedModel: message.resolved_model } : {}),
          ...(message.stream ? { stream: message.stream } : {}),
          ...(message.earlier ? { earlier: message.earlier } : {}),
          ...(message.input ? { input: message.input } : {}),
          ...(message.commands && typeof message.commands_seq === "number" ? { commands: message.commands, commandsSeq: message.commands_seq } : {}),
        });
        return;
      }
      case "session_input":
        this.toTranscript(message.session, { type: "input", stream: message.stream, input: message.input });
        return;
      case "transcript_models":
        if ((message.raw ?? false) !== this.transcripts.get(message.session)?.raw) return;
        this.toTranscript(message.session, { type: "models", models: (message.models ?? []).map(reportedModel), ...(message.resolved_model ? { resolvedModel: message.resolved_model } : {}) });
        return;
      case "transcript_entries":
        if ((message.raw ?? false) !== this.transcripts.get(message.session)?.raw) return;
        this.toTranscript(message.session, { type: "entries", entries: message.entries });
        return;
      case "transcript_commands":
        if ((message.raw ?? false) !== this.transcripts.get(message.session)?.raw) return;
        this.toTranscript(message.session, { type: "commands", seq: message.seq, commands: message.commands });
        return;
      case "transcript_reset":
        if ((message.raw ?? false) !== this.transcripts.get(message.session)?.raw) return;
        this.toTranscript(message.session, { type: "reset" });
        return;
      case "setup_opened":
        if (typeof message.id === "number") this.setupRequests.delete(message.id);
        this.toSetup(message.location, { type: "opened", run: setupRun(message.run), firstLine: message.first_line, lines: message.lines, dropped: message.dropped });
        return;
      case "setup_changed":
        this.toSetup(message.location, { type: "changed", run: setupRun(message.run) });
        return;
      case "setup_reset":
        // The relay ended (daemon lost): the stream is over; the follower opens it again.
        this.toSetup(message.location, { type: "disconnected" });
        return;
      case "setup_output":
        this.toSetup(message.location, { type: "output", run: message.run, firstLine: message.first_line, lines: message.lines, dropped: message.dropped });
        return;
      case "confirmations":
        this.setConfirmations(
          message.items.map((c) => ({
            daemon: daemonId(c.daemon),
            id: c.id,
            operation: c.operation,
            target: c.target,
            requester: c.requester,
            expiresInMs: c.expires_in_ms,
            selfTargeted: c.self_targeted,
            retained: c.retained ?? false,
            ...(c.target_dir != null ? { targetDir: c.target_dir } : {}),
            ...(c.parent != null
              ? { parent: c.parent.kind === "worktree" ? { kind: "worktree" as const, name: c.parent.name, dirName: c.parent.dir_name } : { kind: "project_root" as const } }
              : {}),
            ...(c.unsaved_files != null ? { unsavedFiles: c.unsaved_files } : {}),
            ...(c.unpushed_commits != null ? { unpushedCommits: c.unpushed_commits } : {}),
            ...(c.issue != null
              ? {
                  issue: {
                    repository: c.issue.repository,
                    title: c.issue.title,
                    body: c.issue.body,
                    ...(c.issue.number != null ? { number: c.issue.number } : {}),
                  },
                }
              : {}),
          })),
        );
        return;
      case "permission_requested":
        this.toTranscript(message.session, { type: "permission_requested", prompt: message.prompt });
        return;
      case "permission_resolved":
        this.toTranscript(message.session, { type: "permission_resolved", prompt: message.prompt, resolution: message.resolution });
        return;
      default: {
        if (typeof message.id !== "number") return;
        const setup = this.setupRequests.get(message.id);
        if (setup && message.type === "error") {
          this.setupRequests.delete(message.id);
          if (this.setups.get(setup.location) !== setup) return;
          // Never opened on the server: nothing to close, and nothing to reopen after a drop.
          this.dropSetup(setup);
          emitTo(setup.listeners, message.reason ? { type: "refused", code: message.code, reason: message.reason } : { type: "refused", code: message.code });
          return;
        }
        const transcript = this.transcriptRequests.get(message.id);
        if (transcript && message.type === "error") {
          this.transcriptRequests.delete(message.id);
          if (this.transcripts.get(transcript.session) !== transcript) return;
          // Never opened on the server: nothing to close, and nothing to reopen after a drop.
          this.dropTranscript(transcript);
          emitTo(transcript.listeners, message.reason ? { type: "refused", code: message.code, reason: message.reason } : { type: "refused", code: message.code });
          return;
        }
        const stream = this.terminalRequests.get(message.id);
        if (stream && message.type === "error") {
          this.terminalRequests.delete(message.id);
          this.emit(stream, { type: "refused", reason: message.reason ?? message.code });
          return;
        }
        this.settle(message.id, message);
      }
    }
  }

  private handleSubscribed(message: Extract<Wire.ServerMessage, { type: "subscribed" }>): void {
    this.attempt = 0;
    this.epoch = message.epoch;
    if (this.state.kind !== "connected") this.setState({ kind: "connected" });
    if (!message.snapshot) return;
    const replaced = this.snapshot !== null;
    this.snapshot = snapshotFromWire(message.snapshot);
    this.lastSeq = message.snapshot.seq;
    // A new snapshot may start a new epoch whose seq restarts lower: listeners follow from it.
    for (const entry of this.batchListeners) entry.since = this.lastSeq;
    for (const w of this.waiters.splice(0)) w.resolve(this.snapshot);
    if (replaced) for (const cb of this.snapshotListeners) cb(this.snapshot);
  }

  private handleChanges(wire: Wire.Change[]): void {
    const fresh = wire.filter((c) => c.seq > this.lastSeq).map(changeFromWire);
    if (fresh.length === 0) return;
    this.lastSeq = fresh[fresh.length - 1]!.seq;
    if (this.snapshot) this.snapshot = applyChanges(this.snapshot, fresh);
    for (const { since, cb } of [...this.batchListeners]) {
      const batch = fresh.filter((c) => c.seq > since);
      if (batch.length > 0) cb(batch);
    }
    this.closeGoneTranscripts(fresh);
  }

  /** A transcript whose session left the feed, or whose daemon is no longer online, is over. */
  private closeGoneTranscripts(changes: Change[]): void {
    for (const c of changes) {
      const gone =
        c.kind === "remove" && c.entity.type === "session"
          ? (t: TranscriptStream) => t.session === c.entity.id
          : c.kind === "daemon-status" && c.status !== "online"
            ? (t: TranscriptStream) => t.daemon === c.daemonId
            : null;
      if (!gone) continue;
      for (const t of [...this.transcripts.values()].filter(gone)) {
        this.send({ type: "close_transcript", session: t.session });
        this.dropTranscript(t);
        emitTo(t.listeners, { type: "closed" });
      }
    }
  }

  private toSetup(location: string, event: SetupEvent): void {
    const stream = this.setups.get(location);
    if (stream) emitTo(stream.listeners, event);
  }

  private dropSetup(stream: SetupStream): void {
    if (this.setups.get(stream.location) === stream) this.setups.delete(stream.location);
    for (const [id, s] of this.setupRequests) if (s === stream) this.setupRequests.delete(id);
  }

  private toTranscript(session: string, event: TranscriptEvent): void {
    const stream = this.transcripts.get(session);
    if (stream) emitTo(stream.listeners, event);
  }

  private dropTranscript(stream: TranscriptStream): void {
    if (this.transcripts.get(stream.session) === stream) this.transcripts.delete(stream.session);
    for (const [id, s] of this.transcriptRequests) if (s === stream) this.transcriptRequests.delete(id);
  }

  private toTerminal(session: string, event: TerminalEvent): void {
    const stream = this.terminals.get(session);
    if (stream) this.emit(stream, event);
  }

  private emit(stream: TerminalStream, event: TerminalEvent): void {
    emitTo(stream.listeners, event);
  }

  private dropTerminal(stream: TerminalStream): void {
    if (this.terminals.get(stream.session) === stream) this.terminals.delete(stream.session);
    for (const [id, s] of this.terminalRequests) if (s === stream) this.terminalRequests.delete(id);
  }

  /** The socket is gone: every open stream ends with `disconnected`. */
  private disconnectTerminals(): void {
    const streams = [...this.terminals.values()];
    this.terminals.clear();
    this.terminalRequests.clear();
    for (const stream of streams) this.emit(stream, { type: "disconnected" });
    const transcripts = [...this.transcripts.values()];
    this.transcripts.clear();
    this.transcriptRequests.clear();
    for (const t of transcripts) emitTo(t.listeners, { type: "disconnected" });
    const setups = [...this.setups.values()];
    this.setups.clear();
    this.setupRequests.clear();
    for (const t of setups) emitTo(t.listeners, { type: "disconnected" });
  }

  private send(body: Record<string, unknown>): number {
    const id = this.nextId++;
    this.transport.send(JSON.stringify({ id, ...body }));
    return id;
  }

  private request(body: Record<string, unknown>, timeoutMs = this.options.requestTimeoutMs): Promise<Wire.ServerMessage> {
    if (this.state.kind !== "connected") return Promise.reject(new ApiError("unavailable"));
    return new Promise((resolve, reject) => {
      const id = this.send(body);
      const timer = this.clock.setTimeout(() => this.settle(id, undefined, "timeout"), timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
    });
  }

  private settle(id: number, message?: Wire.ServerMessage, failure?: ApiErrorCode): void {
    const p = this.pending.get(id);
    if (!p) return;
    this.pending.delete(id);
    this.clock.clear(p.timer);
    if (message?.type === "error") p.reject(new ApiError(message.code, message.reason ?? undefined));
    else if (failure || !message) p.reject(new ApiError(failure ?? "unavailable"));
    else p.resolve(message);
  }

  /** Fails requests in flight; with `waiters`, the reads waiting for a first snapshot too. */
  private failAll(waiters = true): void {
    for (const id of [...this.pending.keys()]) this.settle(id, undefined, "unavailable");
    if (waiters) for (const w of this.waiters.splice(0)) w.reject(new ApiError("unavailable"));
  }

  private cancelTimers(): void {
    for (const h of [this.retryTimer, this.pingTimer]) if (h !== undefined) this.clock.clear(h);
    this.retryTimer = this.pingTimer = undefined;
  }

  private setState(next: ConnectionState): void {
    this.state = next;
    // The orchestrator sends the list again on the next socket; the old one is not current.
    if (next.kind !== "connected" && this.confirmations.length) this.setConfirmations([]);
    for (const cb of this.stateListeners) cb(next);
  }
}

/** `raw: true` when asked; nothing otherwise, as an older orchestrator expects (#2061 T266). */
function saveResult(reply: Wire.ServerMessage): ProvisionSaveResult {
  switch (reply.type) {
    case "provisioned_daemon":
      return { outcome: "saved", row: reply.row };
    case "invalid_settings":
      return { outcome: "invalid_settings", fields: reply.fields };
    case "name_in_use":
      return { outcome: "name_in_use", existing: reply.existing };
    default:
      throw new ApiError("internal");
  }
}

/** `open_transcript`'s window fields, absent when the whole transcript is asked for (#3522). */
function windowOption(options: TranscriptOptions | undefined): { tail?: number; from?: number } {
  if (!options?.tail) return {};
  return { tail: options.tail, ...(options.from ? { from: options.from } : {}) };
}

function rawOption(options: TranscriptOptions | undefined): { raw?: true } {
  return options?.raw ? { raw: true } : {};
}

function emitTo<E>(listeners: Set<(e: E) => void>, event: E): void {
  for (const cb of [...listeners]) cb(event);
}

function settingsFromWire(s: Wire.Settings): DaemonSettings {
  return {
    pullRequests: s.pull_requests,
    githubIssues: s.github_issues,
    jira: s.jira,
    worktreeGuard: s.worktree_guard,
    saveTerminalHistory: s.save_terminal_history,
    defaultProvider: s.default_provider,
    defaultPromptTemplate: s.default_prompt_template,
    envIncludeEnabled: s.env_include_enabled,
    envIncludeScriptPath: s.env_include_script_path,
    envIncludeTimeoutSecs: s.env_include_timeout_secs,
  };
}

/** The client's row for one of the wire's changed files (#2098, #2061 M5e5). */
function changedFile(f: { path: string; from?: string | null; status: ChangedFile["status"]; untracked: boolean; added: number; removed: number; binary: boolean; large: boolean }): ChangedFile {
  const file: ChangedFile = { path: f.path, status: f.status, untracked: f.untracked, added: f.added, removed: f.removed, binary: f.binary, large: f.large };
  if (f.from != null) file.from = f.from;
  return file;
}

/** A wire registry project as the web sees it (#2126 M4). */
function registryEntry(row: Wire.RegistryProject): RegistryProjectEntry {
  return {
    identity: row.identity,
    name: row.name,
    repositoryUrl: row.repository_url ?? null,
    defaultBranch: row.default_branch ?? null,
    gitIdentity: row.git_identity ? { name: row.git_identity.name, email: row.git_identity.email } : null,
    token: row.token ?? null,
    tokenChoice: row.token_choice as RegistryProjectEntry["tokenChoice"],
    envAllowlist: [...(row.env_allowlist ?? [])],
    jira: row.jira ? jiraFromWire(row.jira) : null,
    defaultPrompt: row.default_prompt ?? null,
    defaultPromptMax: row.default_prompt_max ?? 0,
    tracker: row.tracker ?? null,
    jiraTokenSaved: row.jira_token_saved ?? false,
    placements: row.placements.map((p) => ({ daemon: p.daemon, path: p.path })),
    repositories: (row.repositories ?? []).map((r) => ({ id: r.id, label: r.label, url: r.url ?? null, defaultBranch: r.default_branch ?? null, harness: r.harness })),
  };
}

/** A project's Jira settings as the wire carries them (#2126 M8); an unset part is left out. */
function jiraToWire(jira: ProjectJiraSettings): Wire.ProjectJira {
  const wire: Wire.ProjectJira = {};
  if (jira.connection) wire.connection = { site: jira.connection.site, project_key: jira.connection.projectKey, email: jira.connection.email };
  if (jira.baseUrl !== null) wire.base_url = jira.baseUrl;
  return wire;
}

function jiraFromWire(jira: Wire.ProjectJira): ProjectJiraSettings {
  const c = jira.connection;
  return { connection: c ? { site: c.site, projectKey: c.project_key, email: c.email } : null, baseUrl: jira.base_url ?? null };
}

/** An upstream credential's auth as the wire carries it (#2175). */
function authToWire(auth: UpstreamAuth): Wire.UpstreamAuthSpec {
  const scheme = auth.scheme?.trim();
  return scheme ? { header: auth.header, scheme } : { header: auth.header };
}

function upstreamEntry(row: Wire.UpstreamCredentialRow): UpstreamEntry {
  return {
    name: row.name,
    url: row.url,
    auth: { header: row.auth.header, scheme: row.auth.scheme ?? null },
    saved: row.saved,
    mappedProjects: [...row.mapped_projects],
  };
}

/** A wire token row as the web sees it (#2126). */
function tokenEntry(row: Wire.GithubTokenRow): GithubTokenEntry {
  return { id: row.id, name: row.name, owner: row.owner ?? null, saved: row.saved, mappedProjects: [...row.mapped_projects] };
}

/** A start script as the wire carries it (#2061 M6a3b). */
function startupScriptToWire(script: StartupScript): Wire.StartupScriptForm {
  return {
    source: script.source.kind === "inline" ? { inline: script.source.text } : { file: script.source.path },
    shell: script.shell ?? null,
    timeout_secs: script.timeoutSecs ?? null,
    on_failure: script.onFailure,
    run: script.run,
    export_env: script.exportEnv,
  };
}

/** The `daemon_env_allowlist` reply by the client's names (#2175, FR-045). */
function envAllowlistFromWire(reply: Wire.ServerMessage): DaemonEnvAllowlist {
  if (reply.type !== "daemon_env_allowlist") throw new ApiError("internal");
  return { editable: reply.editable, names: [...reply.names] };
}

/** The `startup_script` reply by the client's names (#2061 M6a3b). */
function startupScriptFromWire(reply: Wire.ServerMessage): DaemonStartupScript {
  if (reply.type !== "startup_script") throw new ApiError("internal");
  const out: DaemonStartupScript = { editable: reply.editable };
  const s = reply.script;
  if (s != null) {
    const script: StartupScript = {
      source: "inline" in s.source ? { kind: "inline", text: s.source.inline } : { kind: "file", path: s.source.file },
      onFailure: s.on_failure,
      run: s.run,
      exportEnv: s.export_env,
    };
    if (s.shell != null) script.shell = s.shell;
    if (s.timeout_secs != null) script.timeoutSecs = s.timeout_secs;
    out.script = script;
  }
  return out;
}

/** A listed model as the client holds it (#1737). */
function reportedModel(m: { value: string; display_name?: string | null; description?: string | null }): ReportedModel {
  return { value: m.value, ...(m.display_name ? { displayName: m.display_name } : {}), ...(m.description ? { description: m.description } : {}) };
}
