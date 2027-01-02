// The orchestrator API boundary (#1735, contracts/orchestrator-api.md and transport.md). The app gets
// an `Api` only from its `ApiProvider`; the mock and the real client (#1732, #1733) both implement it.
import type { ChecksState, ClaudeMethod, ClaudeSignIn, ClaudeStateReport, ClaudeUnknownReason, ContentEntry, EarlierEntries, SessionCommand, ErrorCode, HandedView, PermissionChoice, ProjectTracker, PermissionPrompt, MemorySnapshot, PermissionResolution, PromptAnswer, PromptImage, PullRequestState, QueuedView, ReviewDecision, SessionInputView, TakenMessage, TurnUsage, TurnView } from "./generated/client-api";
import type { FailureRecord, FieldError, KindSettings, ProvisionedSummary, ProvisionerKind, Step } from "./generated/client-api";
import type { MarkState, TokenRule, Period, Subject as TokenSubject, TokenUseView, AutoFix, DefaultModelRole, CoordinatorChoicesWire, ChildPr, ChildRow, ChildState, CoordinatorCause, CoordinatorRow, CoordinatorRuntime, CoordinatorView, ProjectRepositories, ProjectWarning, QuestionRow, QuestionStatus, TaskRow, BlockCause, BoardLimits, BoardRules, KanbanOverride, Phase, ProjectBoard, TaskBlock, TaskDecision, TaskDecisionRow, TaskHold, TaskFirst, FirstLacks, FirstRoom, FullRoom, RoomKind, Outside, Taker, TaskName, OrderedBy, DecidedHead, TaskPhase, AccessRefusal, FlowRefusal, FlowUnread, MissingItem, TokenReason, WaitCause, PrRow, PrState, CiState, CiReason, PrReview, RepositoryUnsaved, StartEnd, UnsavedWork, WorkerLoss, WorkerPodState, WorkerPodView, LastSizeView, PodSize, WithoutPod, ComingBack, Cited, EvidenceKind, ProposalAnswer, ProposalOutcome, ProposalState, RoomAnswer, RevertOutcome, WorkerChangeRow, WorkerProposal, WorkerSettingRow, WorkerSettingsView, AreaFile, StateFileWrite, ImplementationRules, StepsView, ProjectFlow, Approval, ApprovalChange, ApprovalConfirmation, ApprovalPreview, CoordinatorSettingsRow, CoordinatorSettingRow, TaskSettingRow, SettingCoordinator, SettingInForce, SettingSource, TaskSettingsRow } from "./generated/client-api";
import type { AuthProvider, Change, ConnectionState, DaemonId, DefaultModels, DaemonStatus, LocationId, PermissionMode, ProjectId, SessionId, Snapshot } from "./types";

export type Unsubscribe = () => void;

/** The destructive tool an agent asked the user to confirm (#2284). */
export type ConfirmationOperation =
  | "delete_worktree"
  | "delete_session"
  | "stop_session"
  | "interrupt_session"
  | "send_input"
  | "create_issue"
  | "comment_on_issue"
  | "adopt_worktree";

/** The parent an adoption gives a worktree (BUG-2600): the project folder is no worktree's name. */
export type ConfirmationParent = { kind: "project_root" } | { kind: "worktree"; name: string; dirName: string };

/** What `send_task_feedback` carries (#3178). */
export interface TaskFeedback {
  note?: string;
  /** Sends the item back to implementation, from CI or review. */
  requestChanges?: boolean;
  /** There are draft comments: refuse rather than send the note without them. */
  withComments?: boolean;
  /** The pull request whose drafts go along with the working tree's. */
  pr?: number;
  heads?: DecidedHead[];
}

/** An agent's request that waits for the user (#2284). */
export interface PendingConfirmation {
  daemon: DaemonId;
  id: number;
  operation: ConfirmationOperation;
  /** The worktree's display name, the session's label, or the repository. */
  target: string;
  /** An adoption: the directory name of `target`; agents can change display names, and two may be equal (BUG-2600). */
  targetDir?: string;
  /** An adoption: the parent the worktree gets. */
  parent?: ConfirmationParent;
  /** The asking session's label. */
  requester: string;
  /** Milliseconds left when the list was sent. */
  expiresInMs: number;
  /** The requester is among the sessions the operation ends. */
  selfTargeted: boolean;
  /** A worktree delete: files and commits it would lose. */
  unsavedFiles?: number;
  unpushedCommits?: number;
  /** The agent's call no longer waits; it applies the answer when it asks again, and `expiresInMs` is the retained period's time left (#2349). */
  retained: boolean;
  /**
   * An issue write: all of what is sent to GitHub (#2816). `number` is the issue a comment is for.
   * An allow also covers what the same session later writes to this repository's issues.
   */
  issue?: { repository: string; number?: number; title: string; body: string };
}

export interface OrchestratorApi {
  /** Current snapshot, in the orchestrator's stable order. */
  getSnapshot(): Promise<Snapshot>;
  /** Changes after `sinceSeq`; the callback receives batches in sequence order. */
  subscribe(sinceSeq: number, onBatch: (changes: Change[]) => void): Unsubscribe;
  /** A full snapshot that replaces the store's copy: after a resume the orchestrator could not serve (FR-014). */
  onSnapshot(cb: (snapshot: Snapshot) => void): Unsubscribe;
  /** A session's structured content as the daemon holds it now: a snapshot, not a stream (FR-014b). */
  readSession(ref: SessionRef, options?: TranscriptOptions): Promise<ContentEntry[]>;
  /** Connection state for the banner. */
  connection: { get(): ConnectionState; subscribe(cb: (s: ConnectionState) => void): Unsubscribe };
  /** The signed-in caller's role (#1736 FR-001): from `auth_ok`, then each `role_changed`. */
  caller: { get(): CallerRole; subscribe(cb: (role: CallerRole) => void): Unsubscribe };
  /** Leave `offline` and connect again now. */
  retry(): void;
  /** The agent provider ids a daemon offers, in its order (#2061 FR-001). */
  listProviders(daemon: DaemonId): Promise<string[]>;
  /** Starts a session; resolves with its id once the daemon started it (the feed upserts it).
   * `structured`: run the provider's CLI as a structured session (#2061 M3b); absent lets the daemon decide,
   *   structured for Claude Code, and `false` asks for a terminal one (#2225 FR-003).
   * `model`: a structured Claude Code session's model, stored before its first launch (#1737); absent is the CLI's default.
   * `prompt`: the session's first input, typed once its CLI is ready; a blank one, or one for a plain terminal, types nothing (#2061 M6c3). */
  createSession(where: LocationRef, kind: NewSessionKind, options?: { structured?: boolean; prompt?: string; permissionMode?: PermissionMode; model?: string }): Promise<SessionId>;
  /** Stops a session on its daemon; an ended or unknown one resolves too. */
  endSession(ref: TerminalRef): Promise<void>;
  /** Restarts a session so it re-reads its configuration, mapped MCP upstreams included (#2630); resolves once the daemon did. */
  restartSession(ref: TerminalRef): Promise<void>;
  /** Clears a session's "lost to OOM" marker (#2383 FR-011); the feed upserts the session without it. */
  dismissLostToOom(ref: TerminalRef): Promise<void>;
  /** Sets a session's display name, or clears it with `null` (#2061 FR-013); the feed upserts it. */
  renameSession(ref: TerminalRef, name: string | null): Promise<void>;
  /** Opens a session's terminal stream from `from` (absent: from the oldest retained byte). */
  openTerminal(ref: TerminalRef, from?: TerminalPosition): TerminalHandle;
  /** Follows a structured session's transcript: its history, then each new entry (contracts/structured-ws.md). */
  openTranscript(ref: SessionRef, options?: TranscriptOptions): TranscriptHandle;
  /** Delivers a prompt to a structured session, with its pictures (#2061 M3d); resolves once the daemon took it. */
  sendPrompt(ref: TerminalRef, text: string, images?: PromptImage[]): Promise<void>;
  /** Answers a pending permission prompt; resolves once the agent got it (#2061 M3c). */
  answerPermission(ref: TerminalRef, prompt: number, choice: PermissionChoice): Promise<void>;
  /** Stops turn `turn` of a structured session (#3001); resolves once the daemon read it, also when that turn is over. */
  stopTurn(ref: TerminalRef, turn: number): Promise<void>;
  /** Stops a structured session's agent; its conversation and queue are kept, unlike with `endSession` (#3001). */
  stopSession(ref: TerminalRef): Promise<void>;
  /** Changes a message that waits (#3001); refused `queue_gone`, `queue_pictures_changed`, `queue_edit_outdated`, or as `sendPrompt` is. */
  editQueued(ref: TerminalRef, entry: number, edit: QueuedEdit): Promise<void>;
  /** Removes a message that waits; refused `queue_gone` (#3001). */
  removeQueued(ref: TerminalRef, entry: number): Promise<void>;
  /** Takes a message out of the queue, with its pictures; refused `queue_gone` (#3001). */
  takeQueued(ref: TerminalRef, entry: number): Promise<TakenMessage>;
  /** Sends the messages of a queue on hold; resolves too when nothing was held (#3001). */
  releaseQueue(ref: TerminalRef): Promise<void>;
  /** Hands waiting messages to the agent at its next pause, in the queue's order (#3218); refused `queue_gone`, `needs_turn_end`, `send_now_outdated`, or as `sendPrompt` is. */
  sendNow(ref: TerminalRef, entries: number[]): Promise<void>;
  /** Cancels what turn `turn` runs and hands one message, waiting or handed over, to the agent next; the other waiting ones go on hold (#3218). Refused `turn_ended`, `queue_gone`, `send_now_outdated`, or as `sendPrompt` is. */
  interruptAndSend(ref: TerminalRef, turn: number, entry: number): Promise<void>;
  /** A pending permission prompt's whole input, whose preview may be cut; refused `prompt_closed` once it is answered or withdrawn (#3001). */
  readPermissionInput(ref: TerminalRef, prompt: number): Promise<string>;
  /** The agent requests waiting for the user's answer (#2284): the whole list now and whenever it changes; empty when the connection drops. */
  onConfirmations(cb: (items: PendingConfirmation[]) => void): Unsubscribe;
  /** Answers an agent's pending confirmation: `allow` performs the operation, else it is refused (#2284). */
  answerConfirmation(daemon: DaemonId, id: number, allow: boolean): Promise<void>;
  /** Switches a structured session's permission mode; resolves once the agent took it, rejects `refused` with the agent's reason (#2206 FR-003); the feed upserts the row. */
  setPermissionMode(ref: TerminalRef, mode: PermissionMode): Promise<void>;
  /** Sets a session's reasoning effort, or the agent's default with `null`; the feed upserts it. */
  setEffort(ref: TerminalRef, effort: string | null): Promise<void>;
  /** Sets a session's model (`sonnet`, `opus`, ...), or the CLI's default with `null`; rejects `refused` with the reason, `invalid_model` for a name the app does not accept (#2344 FR-004, FR-005); the feed upserts the row. */
  setModel(ref: TerminalRef, model: string | null): Promise<void>;
  /** Reports the session this window has in view with keyboard focus, or `null` when none: the daemon then reads the session, so its `attention` clears, and counts no attention event for it. Replaces the last report; best effort, so a failure is only a stale report (#2061 M5g1). */
  reportView(ref: TerminalRef | null): Promise<void>;
  /** Adds a git repository root on a daemon as a project; the feed upserts it (#2061 M4b). */
  addProject(daemon: DaemonId, path: string): Promise<void>;
  /** Adds a GitHub repository by URL: the daemon clones it; resolves with the project at once (#2081). */
  addProjectByUrl(daemon: DaemonId, url: string): Promise<ProjectId>;
  /** Each daemon with what the orchestrator's registry holds of it (#2061 M5g3a). Not in the feed: read it when the daemon list changes. */
  listDaemonDetails(): Promise<DaemonDetail[]>;
  /** Removes an offline daemon from the registry; an online one is refused `daemon_online`; the feed removes it and its rows (#2061 M5g3a). */
  forgetDaemon(daemon: DaemonId): Promise<void>;
  /** Ends a daemon's link so it dials again; nothing for an offline daemon (#2061 M5g3a). */
  reconnectDaemon(daemon: DaemonId): Promise<void>;
  /** Creates a one-time enrollment token; the reply is the only place its secret appears. Owner only: `forbidden` otherwise (#1729 FR-019). */
  createEnrollmentToken(request?: EnrollmentTokenRequest): Promise<EnrollmentTokenCreated>;
  /** Every enrollment token, newest first, never with its secret. Owner only (#1729 FR-019). */
  listEnrollmentTokens(): Promise<EnrollmentToken[]>;
  /** Revokes a pending token; a used, revoked or expired one is refused `not_pending`. Owner only (#1729 FR-019). */
  revokeEnrollmentToken(tokenId: string): Promise<void>;
  /** Revokes an enrolled daemon for good and closes its links; `reason` is kept in the audit trail. Owner only (#1729 FR-019). */
  revokeDaemon(daemon: DaemonId, reason: string): Promise<void>;
  /** Every active user with their linked identities, by id. Owner only: `forbidden` otherwise; an orchestrator without it answers `unknown_type` (#1953 FR-001). */
  listUsers(): Promise<UserSummary[]>;
  /** Which provisioner kinds this orchestrator offers (#1957 FR-024); any signed-in role may read it. */
  listProvisioners(): Promise<ProvisionerKind[]>;
  /** Every provisioned daemon: the rows of `Snapshot.provisioned`, for a first load (#1957). */
  listProvisionedDaemons(): Promise<ProvisionedSummary[]>;
  /** Stores a new provisioned daemon, stopped. A bad field or a taken name is a result, not a throw (#1957). Owner only. */
  addProvisionedDaemon(name: string, settings: KindSettings): Promise<ProvisionSaveResult>;
  /** Replaces the settings; refused `not_stopped` unless the daemon is stopped or failed (#1957). */
  editProvisionedDaemon(daemon: string, settings: KindSettings): Promise<ProvisionSaveResult>;
  /** Starts it; progress arrives as `provisioned` upserts. Refused `already_starting`, `kind_unavailable` (#1957). */
  startProvisionedDaemon(daemon: string): Promise<void>;
  /** Stops it. With active sessions the first call answers `confirmation_required`; repeat with `confirmSessions` (#1957 FR-006). */
  stopProvisionedDaemon(daemon: string, confirmSessions?: string[]): Promise<ProvisionStopResult>;
  /** Removes it. Unconfirmed it answers `confirmation_required` with what would be deleted; `confirm: true` deletes (#1957 FR-006). */
  removeProvisionedDaemon(daemon: string, confirm?: boolean): Promise<ProvisionRemoveResult>;
  /** The steps of the last start attempt and its failure, for the detail view (#1957). */
  getStartAttempt(daemon: string): Promise<StartAttempt>;
  /** Replaces a daemon whose version mismatches; refused `has_sessions` while it has any (#1957 FR-007a). */
  replaceProvisionedDaemon(daemon: string): Promise<void>;
  /** Creates an invite; the reply is the only place its token appears. Owner only: `forbidden` otherwise; refusals `invalid_ttl`, `invalid_email` (#1733 FR-012). */
  createInvite(request: InviteRequest): Promise<InviteCreated>;
  /** Changes a user's role; takes effect on that user's next message. Refused `last_owner` when it would leave no owner, `unknown_user` for no such user. Owner only (#1733 FR-012). */
  setUserRole(user: string, role: UserRole): Promise<void>;
  /** Removes a user: their sockets close and their refresh fails. Refused `last_owner`, `unknown_user`. Owner only (#1733 FR-012). */
  removeUser(user: string): Promise<void>;
  /** Unlinks one of the signed-in user's own sign-in identities; refused `last_identity` for the last one, `unknown_identity` when it is not theirs. Owner only (#1733 FR-018). */
  unlinkIdentity(provider: string, subject: string): Promise<void>;
  /** The owner has seen the daemon's one-time upgrade notice (`DaemonDetail.envNotice`): the orchestrator forgets it and `listDaemonDetails` no longer carries it (#2175, FR-046). */
  dismissEnvNotice(daemon: DaemonId): Promise<void>;
  /** The daemon-wide environment allowlist (`session.env_allowlist` of its configuration) and whether it may be changed (#2175, FR-045). */
  getDaemonEnvAllowlist(daemon: DaemonId): Promise<DaemonEnvAllowlist>;
  /** Replaces the daemon-wide allowlist in the daemon's configuration file; resolves with it read back. A reserved name is refused `env_reserved`, a malformed one `env_name_invalid`, a daemon without a file or one whose image or chart fixes it (a pod daemon) `not_editable`, one too old `unsupported`; nothing is saved then. */
  setDaemonEnvAllowlist(daemon: DaemonId, names: string[]): Promise<DaemonEnvAllowlist>;
  /** Forgets a project: its running sessions stop, no file is removed; the feed removes it. */
  forgetProject(daemon: DaemonId, project: ProjectId): Promise<void>;
  /** A project's local and remote-tracking branches, local first. */
  listBranches(daemon: DaemonId, project: ProjectId): Promise<BranchRow[]>;
  /** Creates a worktree on a new or existing branch; resolves with its location id (may take minutes). */
  createWorktree(daemon: DaemonId, project: ProjectId, branch: string, from: WorktreeSource): Promise<LocationId>;
  /** A project's open GitHub issues, or GitHub's hits for `search`, read with the daemon's own `gh` (#2061 M4c2). */
  listIssues(daemon: DaemonId, project: ProjectId, search?: string): Promise<IssueListing>;
  /** A project's open Jira tickets, or Jira's hits for `search`, read with the daemon's own token file (#2061 M4c3b). */
  listTickets(daemon: DaemonId, project: ProjectId, search?: string): Promise<TicketListing>;
  /** Each worktree's pull request, checks and issue state (#2061 M4c2). */
  reviewStatus(daemon: DaemonId, project: ProjectId): Promise<ReviewReading>;
  /** A location's changed files against its base, with the header, from one daemon read (#2098). */
  listChanges(daemon: DaemonId, project: ProjectId, location: LocationId): Promise<ChangeList>;
  /** One changed file's diff; a diff over the size limits is `too_large` until `forceLarge` (#2098). */
  fileDiff(daemon: DaemonId, project: ProjectId, location: LocationId, file: { path: string; from?: string }, options?: { forceLarge?: boolean }): Promise<FileDiff>;
  /** One file's diff of pull request `pr` of the worktree's branch with the pull request as it was read; anchor a comment on `pr` (#2061 M5e6b). Refused `pr_not_found`, `not_in_pr`, `pr_moved`, `pr_too_large`, `github_disabled`; the project root has no pull request (`invalid_input`). */
  prFileDiff(daemon: DaemonId, project: ProjectId, location: LocationId, pr: number, path: string, options?: { forceLarge?: boolean }): Promise<PrFileDiff>;
  /** A location's review comments and whether a send is in progress (#2061 M5e2). */
  getReview(daemon: DaemonId, project: ProjectId, location: LocationId): Promise<ReviewEntry>;
  /** Applies one change to a location's review comments and resolves with the entry read after it; a refused edit is `refused` with the daemon's reason and changes nothing. */
  editReview(daemon: DaemonId, project: ProjectId, location: LocationId, edit: ReviewEdit): Promise<ReviewEntry>;
  /** A project's pull request's changed files, read with the daemon's own `gh`; refused `github_disabled` while pull request status is off (#2061 M5e5). */
  listPrChanges(daemon: DaemonId, project: ProjectId, pr: number): Promise<PrChangeList>;
  /** Marks a file of the working tree, or of pull request `pr`, reviewed on its change now (`reviewed: false` unmarks it); a file with no change is `refused` `not_changed`, one past a pull request's listed files `not_listed` (#2061 M5e3, M5e5). */
  setReviewed(daemon: DaemonId, project: ProjectId, location: LocationId, path: string, reviewed: boolean, pr?: number): Promise<ReviewEntry>;
  /** Types the location's drafts, of the working tree or of pull request `pr`, into its session as one prompt; resolves once typed with the entry read after it. A pull request that is not the branch's is refused `pr_not_found` (#2061 M5e3, M5e6b). */
  sendReview(daemon: DaemonId, project: ProjectId, location: LocationId, pr?: number): Promise<ReviewEntry>;
  /** The daemon's settings as it holds them now (#2061 M5d). */
  getSettings(daemon: DaemonId): Promise<DaemonSettings>;
  /** The Claude plan usage the daemon holds now: the windows still current; `null` while plan usage is off on the daemon or no reading is held (#2061 M6c2). */
  getPlanUsage(daemon: DaemonId): Promise<PlanUsage | null>;
  /** Runs the daemon's Claude sign-in check now (joining one in flight) and resolves with the new report (#1952 FR-011). */
  refreshClaudeState(daemon: DaemonId): Promise<ClaudeStateReport>;
  /** The daemon's default prompt template rendered for a worktree, with the title of the issue or ticket it was made from; `null` when the daemon has no template or it renders blank (#2061 M6c3). */
  renderPromptTemplate(daemon: DaemonId, project: ProjectId, location: LocationId, issueTitle?: string, issueBody?: string): Promise<string | null>;
  /** Changes the named switches and resolves with the settings read back from the daemon; a failed save is a refusal `io_failed`, and a `defaultPromptTemplate` that does not parse is refused `unknown_placeholder` or `unbalanced_brace` with nothing stored (1161 FR-005). */
  updateSettings(daemon: DaemonId, change: SettingsChange): Promise<DaemonSettings>;
  /** The daemon's start script as its configuration file resolved it, and how this start's run of it went; read only (#2061 M6a3). */
  getStartup(daemon: DaemonId): Promise<DaemonStartup>;
  /** The daemon's start script as it is edited, and whether the daemon may change it (#2061 M6a3b). */
  getStartupScript(daemon: DaemonId): Promise<DaemonStartupScript>;
  /** Replaces the daemon's start script, or removes it with `null`; resolves with it read back. It runs at the daemon's next start, never on save. Refusals: `not_editable`, `invalid_startup`, `env_file_set`, `config_invalid`, `io_failed`, and `unsupported` for a daemon too old to edit it. */
  setStartupScript(daemon: DaemonId, script: StartupScript | null): Promise<DaemonStartupScript>;
  /** Whether a token is stored for the project on its daemon; the token itself is never read back. */
  getJiraToken(daemon: DaemonId, project: ProjectId): Promise<boolean>;
  /** Stores a Jira token for the project on its daemon, or removes it with `null`; resolves with whether one is stored. */
  setJiraToken(daemon: DaemonId, project: ProjectId, token: string | null): Promise<boolean>;
  /** The daemon's "GitHub tokens" opt-in and whether it stores a GitHub token; the token itself is never read back (#2061 M5d2). */
  getGithubTokens(daemon: DaemonId): Promise<GithubTokensState>;
  /** Turns the daemon's "GitHub tokens" opt-in on or off; resolves with the state read back. */
  setGithubTokensEnabled(daemon: DaemonId, enabled: boolean): Promise<GithubTokensState>;
  /** Stores a GitHub token on the daemon's machine, or removes it with `null`; a blank one is refused `invalid_token`. */
  setGithubToken(daemon: DaemonId, token: string | null): Promise<GithubTokensState>;
  /** The GitHub tokens the daemon holds for its work now, in task order, never a value (#2126 M6, FR-017); refused `unsupported` by a daemon too old to report them. */
  getHeldTokens(daemon: DaemonId): Promise<HeldTokenEntry[]>;
  /** The tasks a restart of their daemon interrupted: a stateless daemon keeps nothing, so the user restarts them (#2126 M9, FR-023). */
  listInterruptedTasks(): Promise<InterruptedTaskEntry[]>;
  /** Sends an interrupted task's order again with a fresh token; the sessions it held are gone, start them again. Refused `not_found` for a task that is not interrupted (a second click). */
  restartTask(daemon: DaemonId, task: string): Promise<void>;
  /** The orchestrator's named GitHub tokens, in name order; a value is never read back (#2126). */
  listGithubTokens(): Promise<GithubTokenEntry[]>;
  /** Stores a new named token, for a repository owner or none; refused `duplicate_name`, `invalid_name`, `invalid_owner`, `invalid_token` or `forbidden`. */
  addGithubToken(name: string, value: string, owner: string | null): Promise<GithubTokenEntry[]>;
  /** Replaces a token's value and owner, keeping its id and name. */
  replaceGithubToken(token: string, value: string, owner: string | null): Promise<GithubTokenEntry[]>;
  /** Removes a token; without `confirm`, a token projects are mapped to is kept and the answer names them. */
  removeGithubToken(token: string, confirm: boolean): Promise<GithubTokenRemoval>;
  /** The orchestrator's upstream credentials for the MCP relay, in name order; a value is never read back (#2175). */
  listUpstreamCredentials(): Promise<UpstreamEntry[]>;
  /** Stores a new upstream credential; refused `upstream_name_taken`, `invalid_upstream_name`, `invalid_upstream_url`, `invalid_upstream_auth`, `invalid_upstream_value` or `forbidden`. */
  addUpstreamCredential(input: UpstreamInput): Promise<UpstreamEntry[]>;
  /** Changes a credential's value, URL or auth, keeping its name; an absent field is kept. */
  replaceUpstreamCredential(name: string, patch: UpstreamPatch): Promise<UpstreamEntry[]>;
  /** Removes a credential and its mappings; work in hand loses it. */
  removeUpstreamCredential(name: string): Promise<UpstreamEntry[]>;
  /** Makes exactly `names` the upstream credentials of a project (zero or more). */
  mapProjectUpstreams(project: string, names: string[]): Promise<UpstreamEntry[]>;
  /** A project's setup command as the orchestrator holds it, `null` when it has none (#2061 M6a2). */
  getProjectSetup(daemon: DaemonId, project: ProjectId): Promise<string | null>;
  /** Sets a project's setup command, or clears it with `null` or blank text; resolves with what is kept. Never starts a run. */
  setProjectSetup(daemon: DaemonId, project: ProjectId, command: string | null): Promise<string | null>;
  /** Runs the project's setup command at a location; a project with no command is refused `invalid_input`, a run in progress `busy`, an unknown location `not_found`. */
  runSetup(where: LocationRef): Promise<void>;
  /** Ends the setup run at a location and what it started; none running is refused `not_found`. */
  stopSetup(where: LocationRef): Promise<void>;
  /** Follows a location's latest setup run: its state and output so far, then each change and batch. One per location per socket. */
  openSetup(where: LocationRef): SetupHandle;
  /** The orchestrator's project registry, in identity order, with each project's token (#2126 M4). */
  listProjectRegistry(): Promise<RegistryProjectEntry[]>;
  /** Changes one registry project, adding it when its identity is new; an absent field is kept, `token: null` clears the mapping. Refused `not_found` for an unknown token or identity, `forbidden` for a non-owner. */
  updateProject(project: string, patch: RegistryPatch): Promise<RegistryProjectEntry[]>;
  /** Saves a project's Jira API token, or removes it with `null` or blank text; resolves with whether one is saved, never the value (#2341, FR-006). Refused `refused` `unknown_project` for an unknown project, `forbidden` for a non-owner. */
  setProjectJiraToken(project: string, token: string | null): Promise<boolean>;
  /** Dismisses a project's one-time tracker notice so the migration never sets it again (#2341). */
  dismissTrackerNotice(project: string): Promise<void>;
  /** Deletes a registry project placed nowhere with its mappings and `removeCredentials`, which must be exactly the upstream credentials only it uses (#2277, FR-003). Refused `still_placed`, `unknown_project`, `credentials_changed`; `forbidden` for a non-owner. */
  deleteProject(project: string, removeCredentials: string[]): Promise<RegistryProjectEntry[]>;
  /** Adds a repository to a registry project (#2778, FR-083); clones nothing. Refused `invalid_repository_url`, `duplicate_repository`, `repository_in_use`, `unknown_project`; `forbidden` for a viewer. */
  addProjectRepository(project: string, url: string, defaultBranch?: string): Promise<RegistryProjectEntry[]>;
  /** Removes one of a project's repositories (#2778). Refused `unknown_repository`, `last_repository`, `harness_repository`, `unknown_project`. */
  removeProjectRepository(project: string, repository: string): Promise<RegistryProjectEntry[]>;
  /** Makes one of a project's repositories its harness (#2778, FR-090). Refused `unknown_repository`, `unknown_project`. */
  setProjectHarness(project: string, repository: string): Promise<RegistryProjectEntry[]>;
  /** A project's harness warnings, newest first (#2778, FR-095); empty until workspaces record them. */
  listProjectWarnings(project: string): Promise<ProjectWarning[]>;
  /** Every coordinator but `implicit` and the removed ones, by name, with its runtime and no daemon (#2778, FR-001). The feed keeps the snapshot's list current. */
  listCoordinators(): Promise<CoordinatorView[]>;
  /** Creates a coordinator (#2451). Refused `duplicate_name`, `reserved_name`, `invalid_name`, `unknown_project`, `too_many_projects`; `forbidden` for a viewer. */
  createCoordinator(name: string, projects: string[], choices?: CoordinatorChoicesWire): Promise<CoordinatorRow>;
  /** Replaces what a coordinator's session and its workers start on (#2811); running sessions are not changed. Refused `invalid_choice`, `not_found`. */
  setCoordinatorChoices(coordinator: string, choices: CoordinatorChoicesWire): Promise<CoordinatorRow>;
  /** Sets whether a coordinator's workers fix failed checks and conflicts without being asked (#3072); it holds at once for every task without a value of its own. Refused `not_found`, `reserved_name`; `forbidden` for a viewer. */
  setCoordinatorAutoFix(coordinator: string, on: boolean): Promise<CoordinatorRow>;
  /** Sets one default model of Settings, `null` for "Default" (#2992), and answers both; only sessions started afterwards take it. Refused `invalid_choice`; `forbidden` for a viewer. */
  setDefaultModel(role: DefaultModelRole, model: string | null): Promise<DefaultModels>;
  /** Replaces a coordinator's project selection (#2451). Adding to a coordinator that merges without approval needs `confirm` from `previewApproval` (#3247, FR-012): owner only, refused `owner_only`. */
  setCoordinatorProjects(coordinator: string, projects: string[], confirm?: ApprovalConfirmation): Promise<CoordinatorSaveResult>;
  /** Sets or removes (`value: null`) one value of a coordinator (#3247, FR-005). The approval is the owner's (`owner_only`); where merges would go without it, `confirm` names what the preview named. Refused `not_found`; `forbidden` for a viewer. */
  setCoordinatorSetting(coordinator: string, change: CoordinatorSettingChange, confirm?: ApprovalConfirmation): Promise<CoordinatorSaveResult>;
  /** What a change of the approval reaches (#3247, FR-014); changes nothing. Owner only: `forbidden` otherwise. */
  previewApproval(change: ApprovalChange): Promise<ApprovalPreview>;
  /** Sets one value of a task, `value: null` for "default" (#3247, FR-005). The approval is the owner's (`owner_only`); `confirm` names what the preview named where merges would go without it or a "required" of linked tasks is lifted. Refused for a task that ended; `forbidden` for a viewer. */
  setTaskSetting(task: string, change: TaskSettingChange, confirm?: ApprovalConfirmation): Promise<TaskSaveResult>;
  /** Starts a coordinator's session (its state arrives by the feed); with no daemon the orchestrator chooses one, refused `no_capacity` when none is eligible (#2778, R5). */
  startCoordinatorSession(coordinator: string, daemon?: string): Promise<void>;
  /** Starts a `failed` coordinator again (#2460). */
  startCoordinator(coordinator: string): Promise<void>;
  /** Removes a coordinator (#2460) with its workers' pods. Answers `loss`, and removes nothing, while a worker that would lose work is not in `acceptLoss`, the units the user was shown (#2915 FR-020). */
  removeCoordinator(coordinator: string, acceptLoss?: string[]): Promise<CoordinatorRemoveResult>;
  /** Releases the kept pod of a closed worker with its unsaved work (#2915 FR-019). `seen` is the digest of what the user was shown, empty to ask; answers `loss` while it is not of what is unsaved now. Refused `not_kept`; `forbidden` for a viewer. */
  discardWorkerPod(unit: string, seen: string): Promise<WorkerDiscardResult>;
  /** Lets a worker that waits for room go on at its last size (#3079), also when the choice is already made. Refused `not_waiting_for_room`, `has_room`, `last_size_unknown`, `cluster_unavailable` or `not_stored`; `forbidden` for a viewer. */
  continueAtLastSize(unit: string): Promise<void>;
  /** Starts the session of a worker's kept pod again, so that its work can be saved (#2915 FR-019). Refused `not_kept`. */
  startWorkerSession(unit: string): Promise<void>;
  /** A coordinator's children, every page (#2778 M4, FR-020). Refused `not_found`. The feed keeps the snapshot's `children` current. */
  listChildren(coordinator: string): Promise<ChildRow[]>;
  /** A coordinator's queue in position order (#2778 M5, FR-064). Refused `not_found`. The feed keeps the snapshot's `tasks` current. */
  listQueue(coordinator: string): Promise<TaskRow[]>;
  /** The token use of a task or a session (#3141, contracts/client-api.md §1), for any role. Refused `not_found` when nothing is known of it. */
  getTokenUse(subject: TokenSubject, period: Period): Promise<TokenUseView>;
  /** Marks a suggestion of a project or coordinator done or not useful, or opens it again (#3141, contracts/client-api.md §2), for who may change. Refused `invalid`. */
  markSuggestion(subject: TokenSubject, rule: TokenRule, key: string, state: MarkState): Promise<void>;
  /** A task's recorded plan (#2814 FR-021), for any role. Refused `not_found` for a task without one. */
  getTaskPlan(task: string): Promise<TaskPlan>;
  /** Every step of a task's flow with its state (#3061), for any role. Refused `not_found` for a task whose steps are not known. */
  getTaskSteps(task: string): Promise<TaskSteps>;
  /** What the next task of a project runs, or why there is no flow (#3061 US3), for any role; answered within 10 s. It changes nothing. Refused `not_found` for an unknown project. */
  getProjectFlow(project: string): Promise<ProjectFlow>;
  /** Moves a task in TODO to `position` (0 first; past the end means last); starts nothing (#2778 FR-065). Refused `not_found`, `task_running`, `task_finished`. */
  reorderQueueTask(task: string, position: number): Promise<TaskRow>;
  /** Cancels a task in TODO (#2778 FR-065, #2814 FR-053). Refused `not_found`, `task_running`, `task_finished`. */
  cancelQueueTask(task: string): Promise<TaskRow>;
  /** Puts a task on hold (#2956 FR-001): its worker stops and its slot is free until it is resumed. A held one stays as it is. Refused `not_found`, `task_finished`. */
  holdTask(task: string): Promise<TaskRow>;
  /** Sets the same for one task, before what its coordinator says; `default` follows it again (#3072). Refused `not_found`, `task_finished`; `forbidden` for a viewer. */
  setTaskAutoFix(task: string, value: AutoFix): Promise<TaskRow>;
  /** Takes the hold of a task away (#2956 FR-011): it goes on once it has room. Refused `not_found`, `task_finished`. */
  resumeTask(task: string): Promise<TaskRow>;
  /** What room a task lacks to run first and which tasks have it (#2956 FR-019), for any role. Refused `not_found`, `task_finished`. */
  getFirstRoom(task: string): Promise<FirstRoom>;
  /** Runs a task before all others and puts the tasks of `hold` on hold for it, in one step (#2956 FR-019, FR-020). Refused `not_found`, `task_finished`, `held_dependency`, `invalid_argument`. */
  runTaskFirst(task: string, hold: string[]): Promise<TaskRow>;
  /** Takes the mark of a task that runs first away (#2956 FR-015). Refused `not_found`, `task_finished`. */
  clearTaskFirst(task: string): Promise<TaskRow>;
  /** Takes away the task that a task BLOCKED by it comes after (#2814 FR-053). Refused `not_found`, `not_blocked`. */
  removeTaskDependency(task: string): Promise<TaskRow>;
  /**
   * Decides about an item in REVIEW/SHIP at exactly the commits the user saw (#2814 FR-041). `approve` is for the owner.
   * Refused `not_found`, `not_in_review`, `heads_changed`, `already_decided`, `note_required`, `too_large`.
   */
  decideTask(task: string, decision: TaskDecision, heads: DecidedHead[], note?: string): Promise<TaskRow>;
  /** Feedback on a task's changes: the note and the draft comments reach its worker (#3178). */
  sendTaskFeedback(task: string, feedback: TaskFeedback): Promise<TaskRow>;
  /**
   * Takes the approval of an item back while nothing of it was sent to GitHub (#3158); only an owner. Refused
   * `not_found`, `already_merged`, `merge_under_way`, `not_approved`, `merges_without_approval`.
   */
  withdrawApproval(task: string): Promise<TaskRow>;
  /** Tries the merge again that GitHub refused (#2814 FR-044). Refused `not_found`, `not_approved`. */
  retryMerge(task: string): Promise<TaskRow>;
  /** A coordinator's PR monitors (#2778 M6, FR-071, FR-079); read only, the client never writes to GitHub. Refused `not_found`. The feed keeps the snapshot's `prs` current. */
  listPrs(coordinator: string): Promise<PrRow[]>;
  /** Answers a question as the user; the first answer wins (#2778 FR-033). Refused `already_answered` (the message names who answered first), `question_closed`, `not_found`, `too_large`, `invalid_answer`. */
  answerQuestion(requestId: string, answer: QuestionAnswer): Promise<QuestionRow>;
  /** Dismisses an `asker gone` question (#2778 FR-036). Refused `not_found`, `question_closed`. */
  dismissQuestion(requestId: string): Promise<QuestionRow>;
  /** Confirms or declines a coordinator's proposal (#2996 FR-010); `note` goes only with a decline. Every outcome but `confirmed` and `declined` changed nothing. Refused `not_found`, `invalid_answer`. */
  answerWorkerProposal(proposal: string, answer: ProposalAnswer, note?: string): Promise<{ outcome: ProposalOutcome; question: QuestionRow }>;
  /** Whether the cluster has room now for the larger size that an open proposal asks for (#3079), and when that was read, Unix seconds; viewers too. Refused `not_open` or `not_a_larger_size`. */
  proposalRoom(proposal: string): Promise<{ answer: RoomAnswer; at: number }>;
  /** How the workers of `project` run, and its changes, the newest first (#2996 FR-031); `before`: the changes older than that one. Refused `not_found`. */
  workerSettings(project: string, before?: string): Promise<WorkerSettingsView>;
  /** Takes a change back whose value is still in force (#2996 FR-032). Refused `not_found`. */
  revertWorkerChange(change: string): Promise<RevertOutcome>;
  /** The files of a coordinator's state area (#3160). Refused `area_missing`, `daemon_offline`, `daemon_too_old`, `removed`. */
  listStateFiles(coordinator: string): Promise<AreaFile[]>;
  /** One file of it. Refused as `listStateFiles`, and `file_missing`, `invalid_area_path`. */
  readStateFile(coordinator: string, path: string): Promise<StateFileContent>;
  /** Replaces a file if it is still the version `base` (none: it must not exist); a `conflict` wrote nothing. */
  writeStateFile(coordinator: string, path: string, content: string, base?: string): Promise<StateFileWrite>;
  /** A project's implementation rules (#3160). */
  implementationRules(project: string): Promise<ImplementationRules>;
  /** Replaces them if they are still the version `base`; `saved: false` wrote nothing and `rules` is what is there. */
  setImplementationRules(project: string, text: string, base: string): Promise<{ saved: boolean; rules: ImplementationRules }>;
  /** The daemon's issue label to commit type mapping, in order. */
  getLabelMapping(daemon: DaemonId): Promise<LabelType[]>;
  /** Replaces the mapping; resolves with the mapping read back from the daemon. */
  setLabelMapping(daemon: DaemonId, entries: LabelType[]): Promise<LabelType[]>;
}

/** A daemon's stored GitHub token as the web sees it: whether its git and `gh` may use one, and whether one is stored (#2061 M5d2). */
export interface GithubTokensState {
  enabled: boolean;
  saved: boolean;
}

/** One token a daemon holds for a task (#2126 M6, FR-017): never its value. */
export interface HeldTokenEntry {
  /** The token's name. */
  name: string;
  /** The identity of the project the work is for. */
  project: string;
  /** The task's id. */
  task: string;
}

/** A task a restart of its daemon interrupted (#2126 M9, FR-023): names and ids, never a token. */
export interface InterruptedTaskEntry {
  daemon: DaemonId;
  /** The task's id. */
  task: string;
  /** The identity of the project the work is for. */
  project: string;
  /** The location's directory; empty for the project's own checkout. */
  dir: string;
}

/** One of the orchestrator's GitHub tokens (#2126): never its value. */
export interface GithubTokenEntry {
  id: string;
  name: string;
  /** The repository owner it is declared for; `null` never matches by owner. */
  owner: string | null;
  /** Its value is stored. */
  saved: boolean;
  /** The identities of the projects mapped to it. */
  mappedProjects: string[];
}

/** How an upstream credential's value is sent: in `header`, after `scheme` and a space when there is one (#2175). */
export interface UpstreamAuth {
  header: string;
  scheme: string | null;
}

/** One of the orchestrator's upstream credentials (#2175): never its value. */
export interface UpstreamEntry {
  name: string;
  url: string;
  auth: UpstreamAuth;
  /** Its value is stored. */
  saved: boolean;
  /** The identities of the projects mapped to it. */
  mappedProjects: string[];
}

/** A new upstream credential. */
export interface UpstreamInput {
  name: string;
  url: string;
  auth: UpstreamAuth;
  value: string;
}

/** What changes of an upstream credential; an absent field is kept. */
export interface UpstreamPatch {
  value?: string;
  url?: string;
  auth?: UpstreamAuth;
}

/** What a removal did: removed, or kept until the user confirms that these projects lose their token. */
/** A daemon that may run a registry project, and the project's path there (#2126 M4). */
export interface RegistryPlacement {
  daemon: string;
  path: string;
}

/** One project of the orchestrator's registry (#2126 M4, FR-005, FR-023). */
export interface RegistryProjectEntry {
  identity: string;
  name: string;
  repositoryUrl: string | null;
  defaultBranch: string | null;
  gitIdentity: { name: string; email: string } | null;
  /** The id of the token it is mapped to. */
  token: string | null;
  /** Which token it would use: its mapping, the one token of its repository's owner, several (none chosen) or none. */
  tokenChoice: "mapped" | "by_owner" | "ambiguous" | "none";
  /** The names of the daemon variables its sessions and setup scripts also get (#2175); names only. */
  envAllowlist: string[];
  /** Its Jira settings (#2126 M8, FR-026); null until migration or an edit stored them. */
  jira: ProjectJiraSettings | null;
  /** Its default prompt (#2277, FR-016): a new session there starts from it in place of the daemon-wide one; null when none is set. */
  defaultPrompt: string | null;
  /** The longest default prompt it may hold, in characters (FR-018). */
  defaultPromptMax: number;
  /** Its issue tracker (#2341); null until set, when the serving daemon's switches apply. */
  tracker: ProjectTracker | null;
  /** A Jira API token is saved for it (#2341, FR-006); never the value. */
  jiraTokenSaved: boolean;
  placements: RegistryPlacement[];
  /** Its repositories in the order they were added; exactly one is the harness (#2778, FR-080). */
  repositories: RepositoryEntry[];
}

/** One repository of a registry project (#2778, FR-080). */
export interface RepositoryEntry {
  id: string;
  /** Unique in the project: the URL's last segment, `-2`, `-3` on a clash. */
  label: string;
  /** Null for a migrated project that had no URL. */
  url: string | null;
  defaultBranch: string | null;
  harness: boolean;
}

export type { AutoFix, DefaultModelRole, CoordinatorChoicesWire, ChildPr, ChildRow, ChildState, CoordinatorCause, CoordinatorRow, CoordinatorRuntime, CoordinatorView, ProjectRepositories, ProjectWarning, QuestionRow, QuestionStatus, TaskDecision, TaskDecisionRow, TaskHold, TaskFirst, FirstLacks, FirstRoom, FullRoom, RoomKind, Outside, Taker, TaskName, OrderedBy, DecidedHead, TaskRow, BlockCause, BoardLimits, BoardRules, KanbanOverride, Phase, ProjectBoard, TaskBlock, TaskPhase, AccessRefusal, FlowRefusal, FlowUnread, MissingItem, TokenReason, WaitCause, PrRow, PrState, CiState, CiReason, PrReview, RepositoryUnsaved, StartEnd, UnsavedWork, WorkerLoss, WorkerPodState, WorkerPodView, LastSizeView, PodSize, WithoutPod, ComingBack, Cited, EvidenceKind, ProposalAnswer, ProposalOutcome, ProposalState, RoomAnswer, RevertOutcome, WorkerChangeRow, WorkerProposal, WorkerSettingRow, WorkerSettingsView, AreaFile, StateFileWrite, ImplementationRules, Approval, ApprovalChange, ApprovalConfirmation, ApprovalPreview, CoordinatorSettingsRow, CoordinatorSettingRow, TaskSettingRow, SettingCoordinator, SettingInForce, SettingSource, TaskSettingsRow };

/** One file of a coordinator's state area as read; no `content` when it is too large or not text. */
export interface StateFileContent {
  content?: string;
  version: string;
  editable: boolean;
}

/** The user's answer to a question: free text, or one of its options (#2778 M3, FR-033). */
export type QuestionAnswer = { text: string } | { option: string };

/** How `deleteProject` names a project's saved Jira API token among the credentials it removes (#2341, FR-015); the orchestrator's `jira_tokens::CREDENTIAL_NAME`. */
export const JIRA_TOKEN_CREDENTIAL = "Jira API token";

/** A project's Jira settings in the registry (#2126 M8): its connection (never a token) and its issue-link base URL. */
export interface ProjectJiraSettings {
  connection: { site: string; projectKey: string; email: string } | null;
  baseUrl: string | null;
}

/** A change to one registry project: an absent field is kept. */
export interface RegistryPatch {
  token?: string | null;
  repositoryUrl?: string;
  defaultBranch?: string;
  gitIdentity?: { name: string; email: string } | null;
  placements?: RegistryPlacement[];
  /** Replaces the allowlist; a reserved name is refused `env_reserved`, a malformed one `env_name_invalid`, and nothing is saved. */
  envAllowlist?: string[];
  /** Replaces the Jira settings (#2126 M8); a part the daemon would not store is refused and nothing is saved. */
  jira?: ProjectJiraSettings;
  /** Replaces the default prompt (#2277); null or empty clears it. A text that does not parse is refused `unknown_placeholder` or `unbalanced_brace`, one over `defaultPromptMax` `too_long`, and nothing is saved. */
  defaultPrompt?: string | null;
  /** Replaces the issue tracker whole (#2341); a set tracker is changed, never cleared. */
  tracker?: ProjectTracker;
  /** Replaces what the project sets itself for its board (#2814 FR-012); a missing value is the install's default. A value outside its range is refused `invalid_kanban` and nothing is saved. */
  kanban?: KanbanOverride;
  /** Whether an item is merged only after the owner approved it (#2814 FR-049). Owner only. */
  requireApproval?: boolean;
}

/** Which steps of a task ran (#3061). */
export interface TaskSteps {
  /** Another one once a step changed. */
  version: string;
  steps: StepsView;
}

/** A task's recorded plan (#2814 FR-021). */
export interface TaskPlan {
  body: string;
  /** Unix seconds. */
  recordedAt: number;
}

export type GithubTokenRemoval = { kind: "removed"; tokens: GithubTokenEntry[] } | { kind: "confirm"; projects: string[] };

/** One limit window of the Claude plan (`five_hour`, `seven_day`, ...), with the name the daemon gives it. */
export interface PlanWindow {
  key: string;
  name: string;
  /** The used percentage times ten, rounded; above 1000 when the plan is over its limit. */
  usedTenths: number;
  /** When the window resets, in Unix seconds; absent when the source gave none. */
  resetsAt?: number;
}

/** A daemon's Claude plan usage: its current windows, the one to show, and the percentage at which a window warns (#2061 M6c2). */
export interface PlanUsage {
  windows: PlanWindow[];
  /** Index into `windows` of the window the status bar shows. */
  headline: number;
  /** The daemon's warning threshold, a whole percent from 50 to 100. */
  warnPercent: number;
  /** When the daemon accepted the reading, in Unix seconds. */
  obtainedAt: number;
}

/** A daemon's settings as the web sees them (#2061 M5d, contracts/settings-ws.md). */
export interface DaemonSettings {
  pullRequests: boolean;
  githubIssues: boolean;
  jira: boolean;
  worktreeGuard: boolean;
  saveTerminalHistory: boolean;
  /** Read only here. */
  defaultProvider: string;
  /** The text a new worktree's first prompt starts from, with `{issue}` `{issue_title}` `{issue_body}` `{branch}` `{type}` `{name}`; empty for none (#2061 M6c). */
  defaultPromptTemplate: string;
  /** The environment-include script is sourced for new sessions (#2061 M6a1). */
  envIncludeEnabled: boolean;
  /** The script it sources. */
  envIncludeScriptPath: string;
  /** How long it may run, in seconds, as the daemon keeps it (the daemon clamps what is sent). */
  envIncludeTimeoutSecs: number;
}

/** How a run of a daemon's start script ended (#2061 M6a3). */
export type StartupOutcome = "ok" | "skipped" | "warned" | "failed";

/** Why a run counts as a failure: `detail` is the exit status, signal number, error text or path (none for `timeout`). */
export interface StartupReason {
  kind: "exit" | "signal" | "timeout" | "spawn" | "file_missing";
  detail?: string;
}

/** The last run of the start script. `output` holds the end of its output for `warned` and `failed` only. */
export interface StartupRun {
  outcome: StartupOutcome;
  reason?: StartupReason;
  /** Unix seconds. */
  finishedAt: number;
  output: string[];
}

/** A daemon's start script (#2061 M6a3). `policy` is the daemon's own resolved line (script, shell, timeout, on_failure, run); absent when `configured` is false. */
export interface DaemonStartup {
  configured: boolean;
  policy?: string;
  /** A restart-only key changed since the daemon started, so it may not run what its file now says. */
  restartNeeded: boolean;
  last?: StartupRun;
}

/** Where a start script is: its text, kept by the daemon beside its configuration file, or an absolute path on the daemon's machine (#2061 M6a3b). */
export type StartupScriptSource = { kind: "inline"; text: string } | { kind: "file"; path: string };

/** A daemon's start script and how it runs, as it is edited (#2061 M6a3b). Absent `shell` is the daemon's default shell, absent `timeoutSecs` the daemon's default of 300 seconds (1 to 3600). */
export interface StartupScript {
  source: StartupScriptSource;
  shell?: string;
  timeoutSecs?: number;
  onFailure: "refuse" | "warn";
  run: "every_start" | "once_per_container";
  exportEnv: boolean;
}

/** The answer to `getDaemonEnvAllowlist` and `setDaemonEnvAllowlist`: `editable` is false for a daemon with no configuration file and for a daemon whose image or chart fixes its configuration (a pod daemon). */
export interface DaemonEnvAllowlist {
  editable: boolean;
  names: string[];
}

/** The answer to `getStartupScript` and `setStartupScript`: `editable` is false for a daemon with no configuration file and for a daemon whose image or chart fixes its configuration (a pod daemon). */
export interface DaemonStartupScript {
  editable: boolean;
  script?: StartupScript;
}

/** The settings `updateSettings` changes; an absent one is left as it is. */
export type SettingsChange = Partial<Omit<DaemonSettings, "defaultProvider">>;

/** One label of the daemon's mapping and the commit type it selects (`feat`, `fix`, ...). */
export interface LabelType {
  label: string;
  type: string;
}

/** One open GitHub issue (#2061 M4c2). */
export interface IssueRow {
  number: number;
  title: string;
  labels: string[];
  author: string;
  /** RFC 3339. */
  updatedAt: string;
  /** The whole body as plain text, for `{issue_body}`; absent when the daemon sends none (#2198). */
  body?: string;
}

/** What `listIssues` returns: `complete` when every open issue is held, so a search can stay local. */
export interface IssueListing {
  issues: IssueRow[];
  /** GitHub's count of open issues; for a search, the hits held. */
  totalOpen: number;
  complete: boolean;
}

/** One open Jira ticket (#2061 M4c3b). */
export interface TicketRow {
  /** `<PROJECT>-<number>`. */
  key: string;
  number: number;
  title: string;
  labels: string[];
  author: string;
  /** As Jira writes it. */
  updatedAt: string;
  /** Its issue type's name (`Bug`, `Story`, ...), when Jira named one. */
  typeName?: string;
}

/** What `listTickets` returns: `complete` when every open ticket is held, so a search can stay local. */
export interface TicketListing {
  tickets: TicketRow[];
  /** Jira gives no total: the tickets held. */
  totalOpen: number;
  complete: boolean;
}

/** The pull request a worktree's branch is shown with (#2061 M4c2). */
export interface PullRequestBadge {
  number: number;
  title: string;
  url: string;
  state: PullRequestState;
  checks: ChecksState;
  review: ReviewDecision;
  conflict: boolean;
}

/** One worktree's review status: absent fields are none (or unreadable). */
export interface LocationReviewRow {
  pullRequest?: PullRequestBadge;
  issue?: { number: number; open: boolean };
}

/**
 * Review status of a project's worktrees, by location id. `pullRequests` (or `issues`) is `false`
 * while the daemon has that reading off, so a row without one says "off", not "none".
 */
export interface ReviewReading {
  rows: ReadonlyMap<LocationId, LocationReviewRow>;
  pullRequests: boolean;
  issues: boolean;
}

/** What a change list is compared with (#2098): the default branch's merge-base, `HEAD`, or nothing known. */
export type ChangeBase = { kind: "merge_base"; branch: string } | { kind: "unknown"; reason: "no_default_branch" | "no_common_history" } | { kind: "head" };

/** One changed file (#2098); `from` is the old path of a rename. */
export interface ChangedFile {
  path: string;
  from?: string;
  status: "added" | "modified" | "deleted" | "renamed" | "mode_only";
  untracked: boolean;
  added: number;
  removed: number;
  binary: boolean;
  /** Over the size limits: its diff needs `forceLarge`. */
  large: boolean;
}

/** Which version of a file a review comment's lines are numbered in: `old` is a removed line (#2061 M5e2). */
export type ReviewSide = "new" | "old";
/** What a review comment's state means to the user. */
export type CommentStatus = "draft" | "sent" | "applied" | "answered";

/** One review comment on a line range of one side of one file; `reply` once reported, `pr` when it is on a pull request's diff (#2061 M5e2). */
export interface ReviewComment {
  id: string;
  path: string;
  side: ReviewSide;
  start: number;
  end: number;
  quote: string[];
  text: string;
  status: CommentStatus;
  reply?: string;
  pr?: number;
}

/** One file marked reviewed: `current` is false once the file changed since the mark; absent when not known (a pull request's mark) (#2061 M5e3). */
export interface ReviewMark {
  path: string;
  pr?: number;
  current?: boolean;
}

export interface ReviewEntry {
  comments: ReviewComment[];
  sending: boolean;
  marks: ReviewMark[];
}

/** The pull request a comment is anchored on: the head commit of the diff its lines were read at (#2061 M5e6b). */
export interface ReviewPrAnchor {
  number: number;
  headBranch: string;
  headCommit: string;
}

/** A pull request as `prFileDiff` read it (#2061 M5e6b). */
export interface PrHead {
  number: number;
  title: string;
  headBranch: string;
  state: PullRequestState;
  headCommit: string;
}

/** One file's diff of a pull request, with the pull request it was read from (#2061 M5e6b). */
export interface PrFileDiff {
  diff: FileDiff;
  pr: PrHead;
}

/** One change to a location's review comments; `pr` picks a pull request's comments, absent is the working tree; `add` takes the `pr` anchor from `prFileDiff`. */
export type ReviewEdit =
  | { kind: "add"; path: string; side: ReviewSide; start: number; end: number; quote: string[]; text: string; pr?: ReviewPrAnchor }
  | { kind: "set_text"; id: string; text: string }
  | { kind: "delete"; id: string }
  | { kind: "clear_sent"; pr?: number }
  | { kind: "discard_pending"; pr?: number }
  | { kind: "mark"; id: string; outcome: "applied" | "answered"; note: string };

/** A pull request's changed files (#2061 M5e5): the rows sent, every file's count, and those left out. */
export interface PrChangeList {
  files: ChangedFile[];
  total: number;
  omitted: number;
}

/** A location's changes (#2098): `ahead` and `behind` only with a merge-base; `omitted` files are not in `files`. */
export interface ChangeList {
  branch?: string;
  base: ChangeBase;
  ahead?: number;
  behind?: number;
  files: ChangedFile[];
  total: number;
  omitted: number;
}

/** One line of a hunk (#2098), without its line ending; `old` is absent for an added line, `new` for a removed one. */
export interface DiffLine {
  kind: "context" | "added" | "removed";
  old?: number;
  new?: number;
  text: string;
}

/** One hunk of a unified diff (#2098). */
export interface Hunk {
  oldStart: number;
  oldLen: number;
  newStart: number;
  newLen: number;
  section: string;
  lines: DiffLine[];
  oldNoNewline: boolean;
  newNoNewline: boolean;
}

/** One file's diff (#2098). A text diff with no hunks is a file that is unchanged. */
export type FileDiff = { kind: "text"; hunks: Hunk[] } | { kind: "binary" } | { kind: "not_utf8" } | { kind: "mode_only" } | { kind: "too_large"; added: number; removed: number };

/** The capability a daemon announces when it can run the Claude sign-in check on request (#1952 FR-011); an older daemon cannot. */
export const CLAUDE_STATE_CAPABILITY = "claude-state/1";

/** A daemon as the registry holds it (#2061 M5g3a); `lastSeen` is Unix seconds, absent when it never answered. */
export interface DaemonDetail {
  id: DaemonId;
  name: string;
  status: DaemonStatus;
  kind: string;
  protocolVersion: number;
  lastSeen?: number;
  capabilities: string[];
  /** The names of the variables it no longer passes on to sessions (#2175, FR-046): its one-time upgrade notice; absent when none. */
  envNotice?: string[];
  /** Its certificate, for a daemon that enrolled with one (#1729 FR-022). */
  cert?: DaemonCert;
  /** Its last reported memory state (#2383, FR-013); absent when it reported none or has no cgroup figures. */
  memory?: MemorySnapshot;
  /** Its Claude sign-in state as last reported (#1952 FR-007); absent when it never reported, which reads as unknown, never as signed in. */
  claudeState?: ClaudeStateReport;
}

/** Where an enrolled daemon's certificate stands; "renewing" is a hint the UI derives from the expiry, never a state. */
export type CertState = "valid" | "expired" | "revoked";
export interface DaemonCert {
  state: CertState;
  /** Unix seconds its newest certificate expires. */
  expiresAt?: number;
}

/** A user's role (#1733). */
export type UserRole = "owner" | "operator" | "viewer";

/** The signed-in caller's role as the client knows it (#1736): `unknown` until the server says. */
export type CallerRole = UserRole | "unknown";

/** The one rule the UI asks (#1736 FR-002): only an owner or operator may change anything. */
export function mayChange(role: CallerRole): boolean {
  return role === "owner" || role === "operator";
}

/** A role string from the wire as the client holds it: anything it does not know is `unknown`. */
export function callerRoleOf(role: unknown): CallerRole {
  return role === "owner" || role === "operator" || role === "viewer" ? role : "unknown";
}

/** One sign-in identity linked to a user (#1953 FR-001). */
export interface UserIdentity {
  provider: string;
  /** The email the provider reported, when it did. */
  email?: string;
  verified: boolean;
  /** The provider's id for the person: present only on the signed-in user's own identities. */
  subject?: string;
}

/** A step of a provisioned daemon's start (#1957). */
export type ProvisionStep = Step;

/** How a provisioned daemon's start attempt failed, as `ProvisionedSummary.failure` carries it, in camelCase (#1957). */
export interface ProvisionFailure {
  step: ProvisionStep;
  cause: string;
  reason: string;
  elapsedMs: number;
}

/** One step of a start attempt (#1957). */
export interface StartStep {
  step: ProvisionStep;
  done: boolean;
  elapsedMs: number;
}

/** The last start attempt: the steps run in order and why it failed, when it did (#1957). */
export interface StartAttempt {
  steps: StartStep[];
  failure?: ProvisionFailure;
}

/** What an add or an edit answers (#1957): the stored row, or why it was not stored. */
export type ProvisionSaveResult =
  | { outcome: "saved"; row: ProvisionedSummary }
  | { outcome: "invalid_settings"; fields: FieldError[] }
  | { outcome: "name_in_use"; existing: string };

/** What a stop answers (#1957): stopped, or the sessions it would end. */
export type ProvisionStopResult = { outcome: "stopped" } | { outcome: "confirmation_required"; sessions: string[] };

/** What a removal answers (#1957): removed (with what could not be cleaned up), or what it would delete. */
export type ProvisionRemoveResult = { outcome: "removed"; leftovers: string[] } | { outcome: "confirmation_required"; willDelete: string[]; unsaved?: UnsavedWork };

/** What the removal of a coordinator answers (#2915): removed, or the workers that would lose work. */
/** What a save that may need the owner's confirmation answers (#3247, FR-014): stored, or what it reaches now. */
export type CoordinatorSaveResult = { outcome: "saved"; row: CoordinatorRow } | { outcome: "confirmation_outdated"; preview: ApprovalPreview };

/** One value of a coordinator (#3247): `null` removes it. */
export type CoordinatorSettingChange = { setting: "approval"; value: Approval | null };

/** As [`CoordinatorSaveResult`], for one value of a task (#3247). */
export type TaskSaveResult = { outcome: "saved"; row: TaskRow } | { outcome: "confirmation_outdated"; preview: ApprovalPreview };

/** One value of a task (#3247): `null` is "default". */
export type TaskSettingChange = { setting: "approval"; value: Approval | null };

export type CoordinatorRemoveResult = { outcome: "removed" } | { outcome: "loss"; workers: WorkerLoss[] };

/** What a discard answers (#2915): discarded, or what would be lost now. */
export type WorkerDiscardResult = { outcome: "discarded" } | { outcome: "loss"; workers: WorkerLoss[] };

export type { FieldError, KindSettings, ProvisionedSummary, ProvisionerKind };
export type { FailureRecord };

/** An active user as the owner's users screen lists them (#1953 FR-001). */
export interface UserSummary {
  id: string;
  name: string;
  role: UserRole;
  /** Unix seconds. */
  createdAt: number;
  identities: UserIdentity[];
}

/** What an Owner asks of `createInvite` (#1733 FR-012). */
export interface InviteRequest {
  role: UserRole;
  /** The email the invite is addressed to: the provider must verify an equal one. */
  email?: string;
  /** Seconds the invite stays valid, 60 to 2592000; a week when absent. */
  ttlSeconds?: number;
}

/** A created invite: the token is shown once. */
export interface InviteCreated {
  token: string;
  /** Unix seconds after which it cannot be redeemed. */
  expiresAt: number;
}

/** What an Owner asks of `createEnrollmentToken` (#1729 FR-019). */
export interface EnrollmentTokenRequest {
  /** Seconds the token stays valid, 300 to 86400; the orchestrator's default (1 hour) when absent. */
  ttlSeconds?: number;
  label?: string;
  /** The daemon id the token enrolls. */
  boundDaemonId?: string;
}

/** A created token with what a new daemon needs to use it. */
export interface EnrollmentTokenCreated {
  tokenId: string;
  /** The secret, `mce_...`: shown once, never listed. */
  token: string;
  /** Unix seconds after which it cannot be redeemed. */
  expiresAt: number;
  /** The orchestrator's public base URL; empty when it has none. */
  url: string;
  enrollUrl: string;
  /** SHA-256 of the CA certificate, hex: the pin a daemon checks. */
  caSha256: string;
  command: string;
  configLine: string;
}

export type EnrollmentTokenState = "pending" | "redeemed" | "revoked" | "expired";

/** A token as the list shows it: never the secret (#1729 FR-019). Times are Unix seconds. */
export interface EnrollmentToken {
  tokenId: string;
  state: EnrollmentTokenState;
  createdBy?: string;
  createdAt: number;
  expiresAt: number;
  label?: string;
  usedByDaemon?: DaemonId;
}

/** One branch of a project (#2061 M4b): `remote` absent for a local one; `blocked` when checked out somewhere. */
export interface BranchRow {
  name: string;
  remote?: string;
  blocked: boolean;
}

/** Where a new worktree's branch comes from: a fresh one, a local one, or one tracking a remote. */
export type WorktreeSource = "new" | "local" | { remote: string };

/** One model the agent reported it accepts (#1737): `value` is what `setModel` takes. */
export interface ReportedModel {
  value: string;
  displayName?: string;
  description?: string;
}

/** A new text for a message that waits, and the indexes of its pictures that stay. `pictures`: how many it had when the edit began (#3001). */
export interface QueuedEdit {
  text: string;
  keep: number[];
  pictures: number;
}

/** What one open transcript delivers, in order (#2061 M3b, contracts/structured-ws.md). */
export type TranscriptEvent =
  /** The history so far and the prompts pending now; they replace whatever the view held. With them,
   * the session's own command list and the daemon event `seq` it was built from, when the session has
   * reported one (#2351, contracts/commands-ws.md). */
  | { type: "opened"; entries: ContentEntry[]; prompts?: PermissionPrompt[]; models?: ReportedModel[]; resolvedModel?: string; stream?: number; input?: SessionInputView; commands?: SessionCommand[]; commandsSeq?: number; earlier?: EarlierEntries }
  /** The session reported another command list (#2351): the whole list, and its `seq`. */
  | { type: "commands"; seq: number; commands: SessionCommand[] }
  /** The turn, the hold or the waiting messages changed (#3001): the whole new state. `stream` is the
   * number of the open it belongs to; one of another open is late and says nothing. */
  | { type: "input"; stream: number; input: SessionInputView }
  /** The agent's model list or the model it runs changed (#1737): the whole new state. */
  | { type: "models"; models: ReportedModel[]; resolvedModel?: string }
  /** The agent asks the user (#2061 M3c). */
  | { type: "permission_requested"; prompt: PermissionPrompt }
  /** A prompt ended: answered here or elsewhere, or withdrawn. */
  | { type: "permission_resolved"; prompt: number; resolution: PermissionResolution }
  /** Later entries, in `seq` order. */
  | { type: "entries"; entries: ContentEntry[] }
  /** The relay fell behind: drop what is held and open again. */
  | { type: "reset" }
  /** The open was refused: the error `code`, and for `refused` the daemon's snake_case `reason`. */
  | { type: "refused"; code: ApiErrorCode; reason?: string }
  /** The session left the feed or its daemon went away: the transcript is over. */
  | { type: "closed" }
  /** The socket or the daemon's relay was lost: open again once connected. */
  | { type: "disconnected" };

/** One open transcript. `close` stops it; no event follows. */
export interface TranscriptHandle {
  close(): void;
  onEvent(cb: (event: TranscriptEvent) => void): Unsubscribe;
}

/** Where a project's setup run is (#2061 M6a2). */
export type SetupRunState = "running" | "succeeded" | "failed" | "stopped" | "interrupted";

/** A location's latest setup run. */
export interface SetupRun {
  id: number;
  command: string;
  state: SetupRunState;
  /** Why it ended, in the daemon's words (the last line of its output); absent while it runs. */
  reason?: string;
  /** Seconds since the epoch. */
  startedAt: number;
  endedAt?: number;
  /** The index one past its last output line. */
  outputLines: number;
}

/** What one open setup follow delivers, in order (#2061 M6a2). */
export type SetupEvent =
  /** The latest run (`null`: none) and the output lines kept from `firstLine`; they replace whatever the view held. */
  | { type: "opened"; run: SetupRun | null; firstLine: number; lines: string[]; dropped: number }
  /** The run changed state, or its record went away (`null`). */
  | { type: "changed"; run: SetupRun | null }
  /** A batch of a run's output: a gap from the lines held means lines were dropped. */
  | { type: "output"; run: number; firstLine: number; lines: string[]; dropped: number }
  /** The open was refused. */
  | { type: "refused"; code: ApiErrorCode; reason?: string }
  /** The socket or the daemon's relay was lost: open again once connected. */
  | { type: "disconnected" };

/** One open setup follow. `close` stops it; no event follows. */
export interface SetupHandle {
  close(): void;
  onEvent(cb: (event: SetupEvent) => void): Unsubscribe;
}

/** What a new session runs: a login shell, or an AI CLI by provider id. */
export type NewSessionKind = "terminal" | { provider: string };

/** Where a new session starts. */
export interface LocationRef {
  daemon: DaemonId;
  project: ProjectId;
  location: LocationId;
}

/** A terminal session's address on the terminal API. */
export interface TerminalRef {
  daemon: DaemonId;
  session: SessionId;
}

/** A position in a terminal's output: its process's epoch and a byte offset. */
export interface TerminalPosition {
  epoch: number;
  pos: number;
}

/** What one open terminal stream delivers, in order (contracts/terminal-ws.md). */
export type TerminalEvent =
  | { type: "opened"; epoch: number; start: number; pos: number }
  | { type: "output"; epoch: number; pos: number; data: Uint8Array }
  | { type: "gap"; epoch: number; from: number; to: number }
  | { type: "reset"; epoch: number; pos: number }
  | { type: "ended"; exitStatus: number | null }
  /** A request on this stream was refused; `reason` is the daemon's snake_case kind. */
  | { type: "refused"; reason: string }
  /** The socket was lost: the stream is over; open again with `from` once connected. */
  | { type: "disconnected" };

/** One open terminal stream. Input, resize and close are fire-and-forget. */
export interface TerminalHandle {
  /** Sends bytes; `serial` is monotonic per session per socket (the caller keeps it). */
  write(data: Uint8Array, serial: number): void;
  resize(cols: number, rows: number): void;
  /** Stops the stream; no event follows. */
  close(): void;
  onOutput(cb: (event: TerminalEvent) => void): Unsubscribe;
}

export type { ChecksState, ClaudeMethod, ClaudeSignIn, ClaudeStateReport, ClaudeUnknownReason, ContentEntry, EarlierEntries, SessionCommand, HandedView, MemorySnapshot, PermissionChoice, PermissionPrompt, PermissionResolution, PromptAnswer, PromptImage, PullRequestState, QueuedView, ReviewDecision, SessionInputView, TakenMessage, TurnUsage, TurnView };

/** What a transcript shows (#2061 T266). `raw`: also thinking and the CLI lines no other entry
 * shows (kinds `thinking` and `raw`); entries are numbered within what is shown. */
export interface TranscriptOptions {
  raw?: boolean;
  /** `openTranscript` only: answer with the newest `tail` entries of the main agent, and say what
   * was left out in `opened.earlier`; absent, all of them (#3522). */
  tail?: number;
  /** With `tail`: also every entry from this `seq` on. */
  from?: number;
}

/** Where a session lives: what `read_session` needs. */
export interface SessionRef {
  daemon: DaemonId;
  project: ProjectId;
  session: SessionId;
}

/** Held in memory only (FR-006). The token is not enumerable and there is no serialiser. */
export interface AuthSession {
  readonly accessToken: string;
  readonly identity: { readonly name: string };
}
/**
 * Why a sign-in ended without a session. `refused`, `cancelled` and `failed` are the provider's or the
 * connection's; the rest are the orchestrator's answers the page words on their own (#1733 M3, FR-022):
 * `uninvited` (a refusal with no invite presented), `invalidInvite` (a refusal with one), `rateLimited`,
 * `expired` (the code, state or session ran out) and `removed` (the user was removed). The local sign-in
 * (#2270) tells two refusals apart: `noLink` (the page URL carries no access link and there is no session
 * to renew) and `linkUsed` (a link was presented and the orchestrator refused it: used or expired).
 */
export type AuthFailureReason = "refused" | "cancelled" | "failed" | "uninvited" | "invalidInvite" | "rateLimited" | "expired" | "removed" | "noLink" | "linkUsed";
export interface AuthFailure {
  failure: AuthFailureReason;
  /** Which provider it was for, when a sign-in returned from one. */
  providerId?: string;
  providerName?: string;
  /** What the sign-in was started with, so a retry resumes it (the page URL no longer carries it). */
  resume?: SignInOptions;
}
/** What a sign-in is started with. */
export interface SignInOptions {
  /** An invite token or bootstrap code from the page's `?invite=`. */
  invite?: string;
  /** The route to open after sign-in; kept across the trip to the provider. */
  returnTo?: string;
}
/** A sign-in finished after a provider sent the person back. */
export interface SignInReturn {
  session: AuthSession;
  returnTo?: string;
}

export interface AuthService {
  /** Every provider the orchestrator knows; the sign-in page shows only the configured ones. */
  listProviders(): Promise<AuthProvider[]>;
  signIn(providerId: string, options?: SignInOptions): Promise<AuthSession | AuthFailure>;
  /**
   * Finishes a sign-in the provider sent the person back to (`?auth_code=` or `?error=` in the page URL);
   * `null` when the page is not such a return. Only the real service has it.
   */
  completeSignIn?(): Promise<SignInReturn | AuthFailure | null>;
  /** A session from the refresh cookie after a reload, or `null`. Only the real service has it. */
  restoreSession?(): Promise<AuthSession | null>;
  currentSession(): AuthSession | null;
  signOut(): Promise<void>;
  /** The session expired or was revoked mid-use. */
  onSessionLost(cb: () => void): Unsubscribe;
}

export interface Api {
  orchestrator: OrchestratorApi;
  auth: AuthService;
}

export function isAuthFailure(result: object): result is AuthFailure {
  return "failure" in result;
}

/** A session whose token no `JSON.stringify`, spread or `Object.keys` reveals. */
export function createAuthSession(accessToken: string, identity: { name: string }): AuthSession {
  const session = { identity: Object.freeze({ ...identity }) };
  Object.defineProperty(session, "accessToken", { value: accessToken, enumerable: false });
  return Object.freeze(session) as AuthSession;
}

/** The client's own failures plus every code the orchestrator can answer with (FR-015: each maps to a translated line). */
/** The steps of a task as the orchestrator says them (#3061); their fields keep the wire's names. */
export type { FlowLayer, FlowMistake, ProjectFlow, ProjectFlowAction, ProjectFlowStep, PromptForm } from "./generated/client-api";
export type { ActionState, ActionView, LeftOut, MissingStep, RefusedReport, ShortStanding, Standing, StepCommit, StepKnown, StepPart, StepsView, StepState, StepView, TaskStepsRow } from "./generated/client-api";

/** The token use of a task or a session as the orchestrator says it (#3141); its fields keep the wire's names. */
export type {
  AgentRow as UseAgentRow,
  CauseRow,
  CiRoundRow,
  CompactionRow,
  CoordinatorLink,
  Comparison,
  DoneRow,
  EntryRow,
  Evidence,
  FailedRow,
  Figures,
  IncompleteNote,
  MarkState,
  Measures,
  ModelRow,
  Nothing,
  PartRow,
  PeakRow,
  Period,
  RebuildRow,
  RowPart,
  StartupRow,
  SourceItem,
  SideRow,
  SourceRow,
  Subject as TokenSubject,
  SubjectKind,
  SuggestionOwner,
  SuggestionRow,
  TokenRule,
  TokenUseView,
  ToolRow,
  UseRow,
} from "./generated/client-api";

export type ApiErrorCode = "unauthenticated" | "unavailable" | "timeout" | ErrorCode;

export class ApiError extends Error {
  /** For `refused`: the daemon's refusal kind, snake_case (#2061); the client translates it. */
  readonly reason?: string;
  constructor(
    readonly code: ApiErrorCode,
    reason?: string,
  ) {
    super(`orchestrator API: ${code}`);
    this.name = "ApiError";
    if (reason !== undefined) this.reason = reason;
  }
}

/** The close code of a connection upgrade over the per-address limit (#1742, FR-003a): retried after the normal backoff. */
export const RATE_LIMITED_CLOSE = 4429;

/** The close code of an orchestrator shutting down (#1742, FR-007): "service restart"; the client redials within `GOING_AWAY_JITTER_MS`, with no error. */
export const GOING_AWAY_CLOSE = 1012;

/** The most a client waits before redialling after `GOING_AWAY_CLOSE`: a crowd does not return in step, yet a replica is reached at once. */
export const GOING_AWAY_JITTER_MS = 1000;

// Transport seam (contracts/transport.md). The wire frame format belongs to #1732.
export interface Transport {
  open(): void;
  close(): void;
  send(frame: string): void;
  onOpen(cb: () => void): void;
  /** `code` is the WebSocket close code; `fatal` is a policy close (1008): do not retry. */
  onClose(cb: (info: { clean: boolean; code?: number; fatal?: boolean }) => void): void;
  /** The page became visible again (browsers throttle timers while hidden). */
  onVisible?(cb: () => void): void;
  onMessage(cb: (frame: string) => void): void;
}
export type Handle = unknown;
export interface Clock {
  now(): number;
  setTimeout(fn: () => void, ms: number): Handle;
  clear(h: Handle): void;
}
export interface ConnectionOptions {
  baseMs: number;
  maxMs: number;
  random(): number;
  requestTimeoutMs: number;
  /** Attempts before the state turns `offline`; default 8. */
  maxAttempts?: number;
}
