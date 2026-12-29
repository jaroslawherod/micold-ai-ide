// The orchestrator's wire types (generated from the Rust types into ./generated/client-api.ts, #1732)
// mapped onto this package's client types: snake_case fields and kinds become the camelCase the
// client uses. Pure renames; no row is reordered, added or dropped (FR-012).
import type { DiffLine, FileDiff } from "./api";
import type * as Wire from "./generated/client-api";
import {
  daemonId,
  locationId,
  projectId,
  sessionId,
  type Change,
  type Daemon,
  type DaemonStatus,
  type Entity,
  type EntityRef,
  type Location,
  type Project,
  type Session,
  type Snapshot,
} from "./types";

const status = (s: Wire.DaemonStatus): DaemonStatus => (s === "needs_update" ? "needs-update" : s);

const daemon = (d: Wire.Daemon): Daemon => ({ id: daemonId(d.id), name: d.name, status: status(d.status) });
const project = (p: Wire.Project): Project => ({ id: projectId(p.id), daemonId: daemonId(p.daemon_id), name: p.name, ...(p.clone ? { clone: p.clone } : {}), ...(p.identity ? { identity: p.identity } : {}), ...(p.coordinator ? { coordinator: p.coordinator } : {}) });
const location = (l: Wire.Location): Location => ({
  id: locationId(l.id),
  projectId: projectId(l.project_id),
  name: l.name,
  branch: l.branch,
  isDefault: l.is_default,
  ...(l.status && l.status !== "clean" ? { status: l.status } : {}),
  ...(l.parent_id ? { parentId: locationId(l.parent_id) } : {}),
});
const session = (s: Wire.Session): Session => ({
  id: sessionId(s.id),
  locationId: locationId(s.location_id),
  name: s.name,
  kind: s.kind,
  state: s.state,
  reachable: s.reachable,
  ...(s.display_name ? { displayName: s.display_name } : {}),
  ...(s.effort ? { effort: s.effort } : {}),
  ...(s.model ? { model: s.model } : {}),
  ...(s.provider ? { provider: s.provider } : {}),
  ...(s.permission_mode ? { permissionMode: s.permission_mode } : {}),
  ...(s.auto_unavailable ? { autoUnavailable: true } : {}),
  ...(s.lost_to_oom ? { lostToOom: true } : {}),
  ...(s.waiting_for_memory ? { waitingForMemory: true } : {}),
  ...(s.attention ? { attention: true } : {}),
  ...(s.env_received?.length ? { envReceived: [...s.env_received] } : {}),
  ...(s.binding_notice ? { bindingNotice: s.binding_notice } : {}),
  ...(s.reported_model ? { reportedModel: s.reported_model } : {}),
  ...(s.start_failure ? { startFailure: s.start_failure } : {}),
  ...(s.agents?.length ? { agents: s.agents.map((a) => ({ id: a.id, running: a.running, ...(a.agent_type ? { agentType: a.agent_type } : {}) })) } : {}),
});

function entity(e: Wire.Entity): Entity {
  switch (e.type) {
    case "daemon":
      return { type: "daemon", value: daemon(e.value) };
    case "project":
      return { type: "project", value: project(e.value) };
    case "location":
      return { type: "location", value: location(e.value) };
    case "session":
      return { type: "session", value: session(e.value) };
    case "provisioned":
      return { type: "provisioned", value: e.value };
    case "coordinator":
      return { type: "coordinator", value: e.value };
    case "project_repositories":
      return { type: "project-repositories", value: e.value };
    case "project_board":
      return { type: "project-board", value: e.value };
    case "question":
      return { type: "question", value: e.value };
    case "child":
      return { type: "child", value: e.value };
    case "task":
      return { type: "task", value: e.value };
    case "pr":
      return { type: "pr", value: e.value };
    case "worker_settings":
      return { type: "worker-settings", value: e.value };
  }
}

function entityRef(e: Wire.EntityRef): EntityRef {
  switch (e.type) {
    case "daemon":
      return { type: "daemon", id: daemonId(e.id) };
    case "project":
      return { type: "project", id: projectId(e.id) };
    case "location":
      return { type: "location", id: locationId(e.id) };
    case "session":
      return { type: "session", id: sessionId(e.id) };
    case "provisioned":
      return { type: "provisioned", id: e.id };
    case "coordinator":
      return { type: "coordinator", id: e.id };
    case "project_repositories":
      return { type: "project-repositories", id: e.id };
    case "project_board":
      return { type: "project-board", id: e.id };
    case "question":
      return { type: "question", id: e.id };
    case "child":
      return { type: "child", id: e.id };
    case "task":
      return { type: "task", id: e.id };
    case "pr":
      return { type: "pr", id: e.id };
    case "worker_settings":
      return { type: "worker-settings", id: e.id };
  }
}

/** A wire snapshot as the client's snapshot, rows in the same order. */
export function snapshotFromWire(s: Wire.Snapshot): Snapshot {
  return {
    seq: s.seq,
    daemons: s.daemons.map(daemon),
    projects: s.projects.map(project),
    locations: s.locations.map(location),
    sessions: s.sessions.map(session),
    ...(s.provisioned?.length ? { provisioned: s.provisioned } : {}),
    ...(s.coordinators?.length ? { coordinators: s.coordinators } : {}),
    ...(s.project_repositories?.length ? { projectRepositories: s.project_repositories } : {}),
    ...(s.project_boards?.length ? { projectBoards: s.project_boards } : {}),
    ...(s.questions?.length ? { questions: s.questions } : {}),
    ...(s.children?.length ? { children: s.children } : {}),
    ...(s.tasks?.length ? { tasks: s.tasks } : {}),
    ...(s.prs?.length ? { prs: s.prs } : {}),
    ...(s.worker_settings?.length ? { workerSettings: s.worker_settings } : {}),
    ...(s.default_models ? { defaultModels: s.default_models } : {}),
  };
}

/** A wire change as the client's change. */
export function changeFromWire(c: Wire.Change): Change {
  switch (c.kind) {
    case "session_state":
      return { seq: c.seq, kind: "session-state", sessionId: sessionId(c.session_id), state: c.state };
    case "daemon_status":
      return { seq: c.seq, kind: "daemon-status", daemonId: daemonId(c.daemon_id), status: status(c.status) };
    case "upsert":
      return c.after_key == null
        ? { seq: c.seq, kind: "upsert", entity: entity(c.entity) }
        : { seq: c.seq, kind: "upsert", entity: entity(c.entity), afterKey: c.after_key };
    case "remove":
      return { seq: c.seq, kind: "remove", entity: entityRef(c.entity) };
    case "default_models":
      return { seq: c.seq, kind: "default-models", defaultModels: c.default_models };
    case "token_use":
      return {
        seq: c.seq,
        kind: "token-use",
        session: c.session,
        ...(c.task ? { task: c.task } : {}),
        ...(c.project ? { project: c.project } : {}),
        ...(c.coordinator ? { coordinator: c.coordinator } : {}),
        ...(c.handed_by ? { handedBy: c.handed_by } : {}),
      };
  }
}

/** The client's diff for the wire's: the same, with the hunks' keys in camel case. A proposal in the feed keeps the wire's (#2996). */
export function diffFromWire(diff: Wire.FileDiff): FileDiff {
  if (diff.kind !== "text") return diff;
  return {
    kind: "text",
    hunks: diff.hunks.map((h) => ({
      oldStart: h.old_start,
      oldLen: h.old_len,
      newStart: h.new_start,
      newLen: h.new_len,
      section: h.section,
      lines: h.lines.map((l) => {
        const line: DiffLine = { kind: l.kind, text: l.text };
        if (l.old != null) line.old = l.old;
        if (l.new != null) line.new = l.new;
        return line;
      }),
      oldNoNewline: h.old_no_newline,
      newNoNewline: h.new_no_newline,
    })),
  };
}
