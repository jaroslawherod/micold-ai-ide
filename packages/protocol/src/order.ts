// Stable order (FR-011, data-model.md "Row identity and order"): a change mutates a row's value and
// never its position. The arrays stay in the orchestrator's order; nothing here sorts.
import type { Change, Snapshot } from "./types";

/** A row's identity: `daemon/project/location` for a location, `.../session` for a session. */
export type RowKey = string;

type Lists = Pick<Snapshot, "daemons" | "projects" | "locations" | "sessions" | "provisioned" | "coordinators" | "projectRepositories" | "projectBoards" | "questions" | "children" | "tasks" | "prs" | "workerSettings">;
type ListName = keyof Lists;

const LIST: Record<"daemon" | "project" | "location" | "session" | "provisioned" | "coordinator" | "project-repositories" | "project-board" | "question" | "child" | "task" | "pr" | "worker-settings", ListName> = {
  daemon: "daemons",
  project: "projects",
  location: "locations",
  session: "sessions",
  provisioned: "provisioned",
  coordinator: "coordinators",
  "project-repositories": "projectRepositories",
  "project-board": "projectBoards",
  question: "questions",
  child: "children",
  task: "tasks",
  pr: "prs",
  "worker-settings": "workerSettings",
};

/** A row's key in its list: `request_id` for a question (#2778 M3), `unit` for a child (M4), `key` for a PR (M6), `project` for a project's board (#2814) and its workers' settings (#2996), else `id`. */
export const keyOf = (row: object): string => {
  const r = row as { id?: string; request_id?: string; unit?: string; key?: string; number?: number; project?: string };
  if (r.request_id !== undefined) return r.request_id;
  if (r.key !== undefined && r.number !== undefined && r.id === undefined) return r.key;
  if (r.unit !== undefined && r.id === undefined) return r.unit;
  return r.id ?? r.project ?? "";
};

function patch<T extends { id: string }>(list: T[], id: string, edit: (old: T) => T): T[] {
  const at = list.findIndex((x) => x.id === id);
  if (at < 0) return list;
  const next = [...list];
  next[at] = edit(list[at]!);
  return next;
}

function applyOne(snap: Snapshot, change: Change): Snapshot {
  const next: Snapshot = { ...snap, seq: change.seq };
  switch (change.kind) {
    case "session-state":
      next.sessions = patch(snap.sessions, change.sessionId, (s) => ({ ...s, state: change.state }));
      return next;
    case "daemon-status":
      next.daemons = patch(snap.daemons, change.daemonId, (d) => ({ ...d, status: change.status }));
      return next;
    case "upsert": {
      const name = LIST[change.entity.type];
      const list = (snap[name] ?? []) as object[];
      const value = change.entity.value;
      const at = list.findIndex((x) => keyOf(x) === keyOf(value));
      const out = [...list];
      if (at >= 0) out[at] = value;
      else {
        const after = list.findIndex((x) => keyOf(x) === change.afterKey);
        out.splice(after >= 0 ? after + 1 : list.length, 0, value);
      }
      (next as unknown as Record<ListName, unknown>)[name] = out;
      return next;
    }
    case "remove": {
      const name = LIST[change.entity.type];
      const id = change.entity.id;
      (next as unknown as Record<ListName, unknown>)[name] = ((snap[name] ?? []) as object[]).filter((x) => keyOf(x) !== id);
      return next;
    }
    case "default-models":
      next.defaultModels = change.defaultModels;
      return next;
    case "token-use":
      // No list changes: whoever shows token use asks again.
      return next;
  }
}

/**
 * The snapshot after `changes`, applied in sequence order; the input is not touched. A change at or
 * below the snapshot's `seq` (a replay or an old one) is dropped, so state and `seq` never go back.
 */
export function applyChanges(snap: Snapshot, changes: readonly Change[]): Snapshot {
  return changes
    .filter((c) => c.seq > snap.seq)
    .sort((a, b) => a.seq - b.seq)
    .reduce((acc, c) => (c.seq > acc.seq ? applyOne(acc, c) : acc), snap);
}

/**
 * The projects the user owns: a coordinator's state area is left out (#2460 FR-018). It stays in the
 * snapshot so the coordinator's page finds its session (#2778 D18), but no project tree, list or
 * Settings shows it.
 */
export function userProjects<P extends { coordinator?: string }>(projects: readonly P[]): P[] {
  return projects.filter((p) => !p.coordinator);
}

function groupBy<T>(items: readonly T[], key: (item: T) => string): Map<string, T[]> {
  const out = new Map<string, T[]>();
  for (const item of items) out.set(key(item), [...(out.get(key(item)) ?? []), item]);
  return out;
}

/**
 * Every location and session row key, in display order: daemons, then each daemon's projects, then
 * each project's locations and their sessions, each level in snapshot order. Rows whose parent is
 * absent are not displayed and get no key. The client's sidebar tree follows the same order.
 */
export function rowKeys(snap: Snapshot): RowKey[] {
  const projectsOf = groupBy(userProjects(snap.projects), (p) => p.daemonId);
  const locationsOf = groupBy(snap.locations, (l) => l.projectId);
  const sessionsOf = groupBy(snap.sessions, (s) => s.locationId);
  const keys: RowKey[] = [];
  for (const d of snap.daemons)
    for (const p of projectsOf.get(d.id) ?? [])
      for (const l of locationsOf.get(p.id) ?? []) {
        const base = `${d.id}/${p.id}/${l.id}`;
        keys.push(base, ...(sessionsOf.get(l.id) ?? []).map((s) => `${base}/${s.id}`));
      }
  return keys;
}
