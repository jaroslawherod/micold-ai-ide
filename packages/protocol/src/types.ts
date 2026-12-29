// STAND-IN: hand-written entity types for the web client (#1735, data-model.md). #1732's generated
// types replace this file (constitution V); keep every import of them going through this package.

import type { DefaultModelsWire, ChildRow, ClientPermissionMode, PrRow, TaskRow, CoordinatorView, ProjectBoard, ProjectRepositories, ProvisionedSummary, QuestionRow, CloneReason as WireCloneReason, CloneState as WireCloneState, WorkerSettingsMark } from "./generated/client-api";

declare const brand: unique symbol;
/** An opaque id that cannot be passed where another kind of id is expected. */
export type Brand<B extends string> = string & { readonly [brand]: B };

export type DaemonId = Brand<"DaemonId">;
export type ProjectId = Brand<"ProjectId">;
export type LocationId = Brand<"LocationId">;
export type SessionId = Brand<"SessionId">;

export const daemonId = (raw: string): DaemonId => raw as DaemonId;
export const projectId = (raw: string): ProjectId => raw as ProjectId;
export const locationId = (raw: string): LocationId => raw as LocationId;
export const sessionId = (raw: string): SessionId => raw as SessionId;

export type DaemonStatus = "online" | "offline" | "needs-update";
export type SessionKind = "structured" | "terminal";
/** How a structured session asks before Claude uses a tool (#2206): the generated wire type, so the two cannot drift. */
export type PermissionMode = ClientPermissionMode;
export type SessionState = "working" | "waiting" | "idle" | "error" | "stopped";

export interface Daemon {
  id: DaemonId;
  name: string;
  status: DaemonStatus;
}
/** Why a clone by URL failed (#2081, FR-007): the generated wire type, so the two cannot drift. */
export type CloneReason = WireCloneReason;
/** A clone by URL that is not ready yet (#2081); `repo` is `owner/repo`. The generated wire type. */
export type ProjectClone = WireCloneState;
export interface Project {
  id: ProjectId;
  daemonId: DaemonId;
  name: string;
  /** Present while its clone by URL is not ready (#2081). */
  clone?: ProjectClone;
  /** Its identity on the daemon, the key of the orchestrator's registry (#2277, FR-007); absent from an older orchestrator. */
  identity?: string;
  /** The coordinator whose state area it is (#2778 D18): its own session's project, never shown in the project tree or Settings (#2460 FR-018); absent for a user project. */
  coordinator?: string;
}
/** A worktree. */
export interface Location {
  id: LocationId;
  projectId: ProjectId;
  name: string;
  branch: string;
  isDefault: boolean;
  /** Its state on disk when not clean (#2061 M4a); absent for a clean worktree and a project root. */
  status?: LocationStatus;
  /** The worktree it was created from, while that one exists (#2174, FR-022); absent for none and for a
   * project root. May name a location the client does not list: then it has no recorded parent. */
  parentId?: LocationId;
}
/** A worktree that is not clean: its directory is gone, it is locked, or git may prune it. */
export type LocationStatus = "missing" | "locked" | "prunable";
export interface Session {
  id: SessionId;
  locationId: LocationId;
  name: string;
  kind: SessionKind;
  state: SessionState;
  /** The name the user gave it (#2061 FR-013); absent when none is set. */
  displayName?: string;
  /** Its reasoning effort level (#2061 M3c); absent for the agent's default. */
  effort?: string;
  /** Its model choice (#2344); absent for the CLI's default. */
  model?: string;
  /** The model its CLI last reported (#2811); absent before it has. */
  reportedModel?: string;
  /** The AI CLI a structured session runs, by the id `listProviders` uses (#1737); absent for a terminal session. */
  provider?: string;
  /** Its permission mode (#2206); absent for a terminal session. */
  permissionMode?: PermissionMode;
  /** The CLI fell back from Auto to Default when it launched (#2206 FR-009); absent means not. */
  autoUnavailable?: boolean;
  /** Its last run ended in an OOM kill and the marker is not dismissed (#2383 FR-011); absent means not. */
  lostToOom?: boolean;
  /** Queued after a daemon restart until memory allows it to start (#2383 FR-010); absent means not. */
  waitingForMemory?: boolean;
  /** False while its daemon is offline (FR-014a); absent means reachable. */
  reachable?: boolean;
  /** It asked for the user while no window had it in view (#2061 M3d); absent means not. */
  attention?: boolean;
  /** Its subagent runs (#2061 M3d); absent when none. */
  agents?: AgentRow[];
  /** The names of the allowlisted daemon variables it received (#2175, FR-047); never values; absent when none. */
  envReceived?: string[];
  /** Why its last start left out some or all of its MCP servers (#2630, FR-010); names and files only; absent means fully bound. */
  bindingNotice?: BindingNotice;
  /** Why its last start failed, in the daemon's words, while `state` is `error` (#2205); absent otherwise. */
  startFailure?: string;
}
/** The client API's binding notice, tagged by `kind` (#2630). */
export type BindingNotice =
  | { kind: "disabled" }
  | { kind: "unsupported"; reason: string }
  | { kind: "name_taken"; file: string }
  | { kind: "server_unavailable" }
  | { kind: "write_failed"; error: string }
  | { kind: "unbound_at_start" }
  | { kind: "relay_unavailable"; upstreams: string[] };
/** One subagent run of a session (#2061 M3d). */
export interface AgentRow {
  id: string;
  /** The kind of agent, such as `Explore`, when reported. */
  agentType?: string;
  running: boolean;
}
export interface AuthProvider {
  id: string;
  name: string;
  configured: boolean;
}

export type ConnectionState =
  | { kind: "connecting" }
  | { kind: "connected" }
  /** `rateLimited`: the orchestrator closed the last socket 4429 (#1742): it retries after the normal backoff. `rollout`: it said `going_away` and closed 1012 (#1742): the client redials within a second and shows nothing. */
  | { kind: "reconnecting"; attempt: number; rateLimited?: true; rollout?: true }
  | { kind: "offline" };

/** Arrays are in the orchestrator's order; the client never sorts them. */
export interface Snapshot {
  seq: number;
  daemons: Daemon[];
  projects: Project[];
  locations: Location[];
  sessions: Session[];
  /** Provisioned daemons (#1957); absent from an orchestrator that offers none. */
  provisioned?: ProvisionedSummary[];
  /** Coordinators but `implicit` and the removed ones, by name (#2778, FR-001); never a daemon. */
  coordinators?: CoordinatorView[];
  /** Each registry project's repositories, keyed by identity (#2778, SC-014). */
  projectRepositories?: ProjectRepositories[];
  /** What holds on each registry project's board, keyed by `project` (#2814 FR-012); its items are `tasks`. */
  projectBoards?: ProjectBoard[];
  /** The coordinators' questions, oldest first, keyed by `request_id` (#2778 M3, FR-032). */
  questions?: QuestionRow[];
  /** The coordinators' children, keyed by `unit` (#2778 M4, FR-020); the client sorts them (`child.ts`). */
  children?: ChildRow[];
  /** The coordinators' queued tasks, each queue in position order, keyed by `id` (#2778 M5, FR-064). */
  tasks?: TaskRow[];
  /** The coordinators' PR monitors, keyed by `key` (`<project>/<repository>#<number>`; #2778 M6, FR-071). Read only. */
  prs?: PrRow[];
  /** A word per project for its workers' settings, keyed by `project` (#2996): when it is another one, the settings are asked for again. */
  workerSettings?: WorkerSettingsMark[];
  /** The models of a coordinator and of a worker nothing closer chose one for (#2992); absent until they were read. */
  defaultModels?: DefaultModels;
}

/** Settings' default models (#2992): `null` is "Default", the AI CLI's own. */
export type DefaultModels = DefaultModelsWire;

export type Entity =
  | { type: "daemon"; value: Daemon }
  | { type: "project"; value: Project }
  | { type: "location"; value: Location }
  | { type: "session"; value: Session }
  | { type: "provisioned"; value: ProvisionedSummary }
  | { type: "coordinator"; value: CoordinatorView }
  | { type: "project-repositories"; value: ProjectRepositories }
  | { type: "project-board"; value: ProjectBoard }
  | { type: "question"; value: QuestionRow }
  | { type: "child"; value: ChildRow }
  | { type: "task"; value: TaskRow }
  | { type: "pr"; value: PrRow }
  | { type: "worker-settings"; value: WorkerSettingsMark };

export type EntityRef =
  | { type: "daemon"; id: DaemonId }
  | { type: "project"; id: ProjectId }
  | { type: "location"; id: LocationId }
  | { type: "session"; id: SessionId }
  | { type: "provisioned"; id: string }
  | { type: "coordinator"; id: string }
  | { type: "project-repositories"; id: string }
  | { type: "project-board"; id: string }
  | { type: "question"; id: string }
  | { type: "child"; id: string }
  | { type: "task"; id: string }
  | { type: "pr"; id: string }
  | { type: "worker-settings"; id: string };

export type Change =
  | { seq: number; kind: "session-state"; sessionId: SessionId; state: SessionState }
  | { seq: number; kind: "daemon-status"; daemonId: DaemonId; status: DaemonStatus }
  | { seq: number; kind: "upsert"; entity: Entity; afterKey?: string }
  | { seq: number; kind: "remove"; entity: EntityRef }
  | { seq: number; kind: "default-models"; defaultModels: DefaultModels }
  /** Token use was stored for a session (#3141): a view it touches is stale. In no snapshot. */
  | { seq: number; kind: "token-use"; session: string; task?: string; project?: string; coordinator?: string; handedBy?: string };

/** Exhaustiveness guard for a `switch` over a literal union. */
export function assertNever(value: never): never {
  throw new Error(`unexpected value: ${JSON.stringify(value)}`);
}
