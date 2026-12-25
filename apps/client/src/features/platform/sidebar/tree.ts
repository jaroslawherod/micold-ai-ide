// The sidebar tree (2174 FR-018, FR-020, FR-022; data-model *Sidebar tree row*, contracts/location-parent.md
// *Client rule*): daemon › project › worktree › session, worktrees nested under the worktree they were
// created from. A project's only top-level child is its `default` row; a worktree whose parent id is
// absent, unlisted, of another project or closes a cycle nests under `default`. Keys are `store.ts`'s
// row keys, so selection and focus survive a worktree moving to another parent.
import type {
  Daemon,
  Location,
  Project,
  RowKey,
  Session,
  Snapshot,
} from "@micold/protocol";
import { userProjects } from "@micold/protocol";

interface RowBase {
  key: RowKey;
  /** Under an offline daemon: shown greyed, still focusable. */
  offline: boolean;
}
export interface DaemonTreeRow extends RowBase {
  kind: "daemon";
  daemon: Daemon;
  children: TreeRow[];
}
export interface ProjectTreeRow extends RowBase {
  kind: "project";
  project: Project;
  children: TreeRow[];
}
export interface WorktreeTreeRow extends RowBase {
  kind: "worktree";
  location: Location;
  project: Project;
  /** Its sessions, then its child worktrees. */
  children: TreeRow[];
}
export interface SessionTreeRow extends RowBase {
  kind: "session";
  session: Session;
  /** The daemon that owns it, for an action on the row (#2383). */
  daemon: Daemon["id"];
}
export type TreeRow =
  | DaemonTreeRow
  | ProjectTreeRow
  | WorktreeTreeRow
  | SessionTreeRow;

/** A row as shown: its place in the tree for `aria-level`, `aria-setsize` and `aria-posinset`. */
export interface VisibleRow {
  key: RowKey;
  row: TreeRow;
  /** 1 for a daemon. */
  level: number;
  parentKey?: RowKey;
  setSize: number;
  posInSet: number;
  /** Has children to show (under a filter: children that match or lead to a match). */
  expandable: boolean;
  expanded: boolean;
}

const trees = new WeakMap<Snapshot, DaemonTreeRow[]>();

/** The worktree `location` nests under: its recorded parent when valid, else the project's default. */
function parentOf(
  location: Location,
  byId: ReadonlyMap<string, Location>,
  root: Location | undefined,
): Location | undefined {
  if (location === root) return undefined;
  const seen = new Set<string>([location.id]);
  let at: Location | undefined = location;
  // Follow the chain: a cycle, or a link out of the project, falls back to the default row.
  while (at && at !== root) {
    const next: Location | undefined =
      at.parentId === undefined ? undefined : byId.get(at.parentId);
    if (!next) break;
    if (next.id === location.id) return root;
    if (seen.has(next.id)) break;
    seen.add(next.id);
    at = next;
  }
  const direct =
    location.parentId === undefined ? undefined : byId.get(location.parentId);
  return direct ?? root;
}

/** The tree of a snapshot, each level in snapshot order (memoised per snapshot). */
export function buildTree(snapshot: Snapshot): DaemonTreeRow[] {
  const cached = trees.get(snapshot);
  if (cached) return cached;
  const daemons = new Map<string, DaemonTreeRow>();
  for (const daemon of snapshot.daemons)
    daemons.set(daemon.id, {
      kind: "daemon",
      key: daemon.id,
      daemon,
      offline: daemon.status === "offline",
      children: [],
    });
  const projects = new Map<string, ProjectTreeRow>();
  for (const project of userProjects(snapshot.projects)) {
    const d = daemons.get(project.daemonId);
    if (!d) continue;
    const row: ProjectTreeRow = {
      kind: "project",
      key: `${d.key}/${project.id}`,
      project,
      offline: d.offline,
      children: [],
    };
    d.children.push(row);
    projects.set(project.id, row);
  }
  const ofProject = new Map<string, Location[]>();
  for (const location of snapshot.locations) {
    if (!projects.has(location.projectId)) continue;
    const list = ofProject.get(location.projectId);
    if (list) list.push(location);
    else ofProject.set(location.projectId, [location]);
  }
  const worktrees = new Map<string, WorktreeTreeRow>();
  const childWorktrees = new Map<string, WorktreeTreeRow[]>();
  for (const [projectId, locations] of ofProject) {
    const p = projects.get(projectId)!;
    const byId = new Map(locations.map((l) => [l.id as string, l]));
    const root = locations.find((l) => l.isDefault);
    for (const location of locations) {
      const row: WorktreeTreeRow = {
        kind: "worktree",
        key: `${p.key}/${location.id}`,
        location,
        project: p.project,
        offline: p.offline,
        children: [],
      };
      worktrees.set(location.id, row);
    }
    for (const location of locations) {
      const row = worktrees.get(location.id)!;
      const parent = parentOf(location, byId, root);
      if (!parent) p.children.push(row);
      else {
        const list = childWorktrees.get(parent.id);
        if (list) list.push(row);
        else childWorktrees.set(parent.id, [row]);
      }
    }
  }
  for (const session of snapshot.sessions) {
    const w = worktrees.get(session.locationId);
    if (w)
      w.children.push({
        kind: "session",
        key: `${w.key}/${session.id}`,
        session,
        daemon: w.project.daemonId,
        offline: w.offline,
      });
  }
  // Sessions first, then child worktrees.
  for (const [id, list] of childWorktrees)
    worktrees.get(id)!.children.push(...list);
  const tree = [...daemons.values()];
  trees.set(snapshot, tree);
  return tree;
}

/** Daemons, projects and `default` rows: expanded until the user says otherwise. */
export function defaultExpanded(tree: readonly TreeRow[]): Set<RowKey> {
  const keys = new Set<RowKey>();
  for (const d of tree) {
    keys.add(d.key);
    if (d.kind !== "daemon") continue;
    for (const p of d.children) {
      keys.add(p.key);
      if (p.kind !== "project") continue;
      for (const w of p.children)
        if (w.kind === "worktree" && w.location.isDefault) keys.add(w.key);
    }
  }
  return keys;
}

/** The keys of every row above `session`'s row, outermost first; `undefined` when it is not in the tree.
 * Opening them shows the open session's row wherever its worktree nests (M4b). */
export function ancestorKeys(tree: readonly TreeRow[], session: Session["id"]): RowKey[] | undefined {
  for (const row of tree) {
    if (row.kind === "session") {
      if (row.session.id === session) return [];
      continue;
    }
    const below = ancestorKeys(row.children, session);
    if (below) return [row.key, ...below];
  }
  return undefined;
}

/** What a filter matches a row by: a project's name, a worktree's name or branch, a session's label. */
export function rowNames(
  row: TreeRow,
  sessionName: (s: Session) => string,
  defaultLabel?: string,
): string[] {
  switch (row.kind) {
    case "daemon":
      return [];
    case "project":
      return [row.project.name];
    case "worktree":
      // The default worktree is shown as `defaultLabel` (2198 FR-001) and still found by its own name.
      return [row.location.name, row.location.branch, ...(row.location.isDefault && defaultLabel ? [defaultLabel] : [])];
    case "session":
      return [sessionName(row.session)];
  }
}

function childrenOf(row: TreeRow): readonly TreeRow[] {
  return row.kind === "session" ? [] : row.children;
}

const defaultName = (s: Session) => s.displayName || s.name;

/**
 * The rows shown, in order. With a `filter`, only rows whose name holds it (case-insensitively) and
 * their ancestors show, ancestors forced open, and `expanded` is left as it was; none match: `[]`.
 */
export function visibleRows(
  tree: readonly TreeRow[],
  expanded: ReadonlySet<RowKey>,
  filter = "",
  sessionName: (s: Session) => string = defaultName,
  defaultLabel?: string,
): VisibleRow[] {
  const needle = filter.trim().toLowerCase();
  const out: VisibleRow[] = [];
  // Under a filter: whether a row, or a row below it, matches.
  const keep = new Map<TreeRow, boolean>();
  const matches = (row: TreeRow): boolean => {
    const known = keep.get(row);
    if (known !== undefined) return known;
    let any = rowNames(row, sessionName, defaultLabel).some((n) =>
      n.toLowerCase().includes(needle),
    );
    for (const c of childrenOf(row)) if (matches(c)) any = true;
    keep.set(row, any);
    return any;
  };
  const walk = (
    rows: readonly TreeRow[],
    level: number,
    parentKey: RowKey | undefined,
  ) => {
    const shown = needle ? rows.filter(matches) : rows;
    shown.forEach((row, i) => {
      const kids = needle ? childrenOf(row).filter(matches) : childrenOf(row);
      const expandable = kids.length > 0;
      const open = expandable && (needle ? true : expanded.has(row.key));
      out.push({
        key: row.key,
        row,
        level,
        parentKey,
        setSize: shown.length,
        posInSet: i + 1,
        expandable,
        expanded: open,
      });
      if (open) walk(childrenOf(row), level + 1, row.key);
    });
  };
  walk(tree, 1, undefined);
  return out;
}

/** Every worktree depth-first (a worktree, then the worktrees under it), with its sessions: the tree's order. */
export function worktreesInOrder(
  snapshot: Snapshot,
): {
  daemon: Daemon;
  project: Project;
  row: WorktreeTreeRow;
  sessions: SessionTreeRow[];
}[] {
  const out: {
    daemon: Daemon;
    project: Project;
    row: WorktreeTreeRow;
    sessions: SessionTreeRow[];
  }[] = [];
  const visit = (daemon: Daemon, project: Project, row: TreeRow) => {
    if (row.kind !== "worktree") return;
    out.push({
      daemon,
      project,
      row,
      sessions: row.children.filter(
        (c): c is SessionTreeRow => c.kind === "session",
      ),
    });
    for (const c of row.children) visit(daemon, project, c);
  };
  for (const d of buildTree(snapshot))
    for (const p of d.children)
      if (p.kind === "project")
        for (const w of p.children) visit(d.daemon, p.project, w);
  return out;
}
