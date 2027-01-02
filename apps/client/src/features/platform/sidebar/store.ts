// The client's copy of the orchestrator snapshot (FR-010, FR-011, FR-013; data-model.md "Row
// identity and order"). Changes from the feed update row values in place; nothing here sorts, so a
// row keeps its index for as long as it exists.
import { createStore, type StoreApi } from "zustand/vanilla";
import {
  applyChanges,
  userProjects,
  type Api,
  type ChildRow,
  type ConnectionState,
  type Daemon,
  type DaemonStatus,
  type Location,
  type Project,
  type PrRow,
  type RowKey,
  type Session,
  type Snapshot,
  type TaskRow,
} from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";
import { errorKeyOf } from "../../../platform/api/errors";
import { worktreesInOrder, type SessionTreeRow, type WorktreeTreeRow } from "./tree";

export interface SnapshotState {
  snapshot: Snapshot | null;
  connection: ConnectionState;
  /** The first snapshot could not be loaded. */
  failed: boolean;
  /** Why it could not; null while `failed` is false. */
  failure: MessageId | null;
  /** The first snapshot is asked for. */
  loading: boolean;
  /** Client time of the last snapshot or change applied: the age of the "last known" data. */
  updatedAt: number | null;
  /** Load the snapshot and follow the feed; returns the stop function. */
  start(): () => void;
  /** Asks for the first snapshot again after a failure; nothing once there is one, or while it is asked for. */
  reload(): void;
  /** The coordinators whose older finished items are loaded into `snapshot` (#3549). */
  loadedOlder: ReadonlySet<string>;
  /** Reads what the feed leaves out of these coordinators' finished workers, tasks and pull requests; rejects on failure. */
  loadOlder(coordinators: readonly string[]): Promise<void>;
}

/** What was read on request, beside what the feed carries. */
interface History {
  children: ChildRow[];
  tasks: TaskRow[];
  prs: PrRow[];
}

/** The feed's rows, then the read ones it does not carry. The feed's row of an item wins. */
function withHistory(feed: Snapshot, history: History): Snapshot {
  if (!history.children.length && !history.tasks.length && !history.prs.length) return feed;
  // A removed coordinator takes what was read of it along.
  const known = new Set((feed.coordinators ?? []).map((c) => c.id));
  const add = <T extends { coordinator: string }>(rows: T[] | undefined, read: T[], id: (row: T) => string): T[] => {
    const held = new Set((rows ?? []).map(id));
    return [...(rows ?? []), ...read.filter((r) => known.has(r.coordinator) && !held.has(id(r)))];
  };
  return {
    ...feed,
    children: add(feed.children, history.children, (c) => c.unit),
    tasks: add(feed.tasks, history.tasks, (t) => t.id),
    prs: add(feed.prs, history.prs, (p) => p.key),
  };
}

export function createSnapshotStore(api: Api, now: () => number = Date.now): StoreApi<SnapshotState> {
  const { orchestrator } = api;
  /** `start`'s load, while started. */
  let ask: (() => void) | undefined;
  /** What the feed says, without what was read on request. */
  let feed: Snapshot | null = null;
  const history: History = { children: [], tasks: [], prs: [] };
  return createStore<SnapshotState>()((set, get) => ({
    snapshot: null,
    connection: orchestrator.connection.get(),
    failed: false,
    failure: null,
    loading: false,
    updatedAt: null,
    loadedOlder: new Set<string>(),
    async loadOlder(coordinators) {
      const wanted = coordinators.filter((c) => !get().loadedOlder.has(c));
      const read = await Promise.all(
        wanted.map((c) => Promise.all([orchestrator.listChildren(c), orchestrator.listQueue(c), orchestrator.listPrs(c)])),
      );
      // Another list may have read one of them meanwhile.
      const done = get().loadedOlder;
      read.forEach(([children, tasks, prs], at) => {
        if (done.has(wanted[at]!)) return;
        history.children.push(...children);
        history.tasks.push(...tasks);
        history.prs.push(...prs);
      });
      set({ loadedOlder: new Set([...done, ...wanted]), ...(feed ? { snapshot: withHistory(feed, history) } : {}) });
    },
    reload() {
      if (!get().snapshot && !get().loading) ask?.();
    },
    start() {
      let stopped = false;
      let unsubscribeFeed = () => {};
      // Load the first snapshot and follow the feed from it; again when the connection comes up
      // while there is still nothing to show (the orchestrator was down at open, US1 scenario 4).
      let round = 0;
      const load = () => {
        const mine = ++round;
        set({ loading: true });
        orchestrator.getSnapshot().then(
          (first) => {
            if (stopped || get().snapshot) return;
            feed = first;
            set({ snapshot: withHistory(feed, history), failed: false, failure: null, loading: false, updatedAt: now() });
            unsubscribeFeed = orchestrator.subscribe(first.seq, (batch) => {
              if (!feed) return;
              feed = applyChanges(feed, batch);
              set({ snapshot: withHistory(feed, history), updatedAt: now() });
            });
          },
          (err: unknown) => {
            // An older ask, or one that a snapshot overtook, says nothing.
            if (!stopped && mine === round && !get().snapshot) set({ failed: true, failure: errorKeyOf(err), loading: false });
          },
        );
      };
      const unsubscribeConnection = orchestrator.connection.subscribe((connection) => {
        set({ connection });
        if (connection.kind === "connected" && !get().snapshot) load();
      });
      // A snapshot the orchestrator sent in place of a resume it could not serve replaces ours.
      const unsubscribeSnapshot = orchestrator.onSnapshot((next) => {
        if (stopped) return;
        feed = next;
        set({ snapshot: withHistory(next, history), failed: false, failure: null, loading: false, updatedAt: now() });
      });
      ask = load;
      load();
      return () => {
        stopped = true;
        if (ask === load) ask = undefined;
        unsubscribeFeed();
        unsubscribeSnapshot();
        unsubscribeConnection();
      };
    },
  }));
}

/** Row key to index, in the tree's order (2174 FR-018): a worktree, its sessions, then the worktrees under it. */
export function orderIndex(snapshot: Snapshot): Map<RowKey, number> {
  const keys = worktreesInOrder(snapshot).flatMap((w) => [w.row.key, ...w.sessions.map((s) => s.key)]);
  return new Map(keys.map((key, i) => [key, i]));
}

const models = new WeakMap<WorktreeTreeRow, LocationRowModel>();

/** A tree's worktree row as the row model its actions take (memoised per row, so callbacks see one object). */
export function locationModel(row: WorktreeTreeRow): LocationRowModel {
  const cached = models.get(row);
  if (cached) return cached;
  const sessions = row.children.filter((c): c is SessionTreeRow => c.kind === "session").map((c) => ({ key: c.key, session: c.session }));
  const model: LocationRowModel = { key: row.key, location: row.location, project: row.project, sessions };
  models.set(row, model);
  return model;
}

/** A daemon's rows are stale while it is offline or the orchestrator connection is not up (FR-013). */
export function isStale(status: DaemonStatus, connection: ConnectionState): boolean {
  return status === "offline" || connection.kind !== "connected";
}

export interface SessionRowModel {
  key: RowKey;
  session: Session;
}
export interface LocationRowModel {
  key: RowKey;
  location: Location;
  project: Project;
  sessions: SessionRowModel[];
}
export interface ProjectGroup {
  key: RowKey;
  project: Project;
  locations: LocationRowModel[];
}
export interface DaemonGroup {
  key: RowKey;
  daemon: Daemon;
  projects: ProjectGroup[];
}

const trees = new WeakMap<Snapshot, DaemonGroup[]>();

/** Daemons, their projects, worktrees and sessions, each in snapshot order (memoised per snapshot). */
export function sidebarTree(snapshot: Snapshot): DaemonGroup[] {
  const cached = trees.get(snapshot);
  if (cached) return cached;
  const daemons = new Map<string, DaemonGroup>();
  for (const daemon of snapshot.daemons) daemons.set(daemon.id, { key: daemon.id, daemon, projects: [] });
  const projects = new Map<string, ProjectGroup>();
  for (const project of userProjects(snapshot.projects)) {
    const parent = daemons.get(project.daemonId);
    if (!parent) continue;
    const group: ProjectGroup = { key: `${parent.key}/${project.id}`, project, locations: [] };
    parent.projects.push(group);
    projects.set(project.id, group);
  }
  const locations = new Map<string, LocationRowModel>();
  for (const location of snapshot.locations) {
    const parent = projects.get(location.projectId);
    if (!parent) continue;
    const row: LocationRowModel = { key: `${parent.key}/${location.id}`, location, project: parent.project, sessions: [] };
    parent.locations.push(row);
    locations.set(location.id, row);
  }
  for (const session of snapshot.sessions) {
    const parent = locations.get(session.locationId);
    if (parent) parent.sessions.push({ key: `${parent.key}/${session.id}`, session });
  }
  const tree = [...daemons.values()];
  trees.set(snapshot, tree);
  return tree;
}
