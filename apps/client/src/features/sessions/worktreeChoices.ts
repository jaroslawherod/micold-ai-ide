// The worktrees a new session can go to (2310 data-model.md): every location with its project, whether
// its daemon is live, whether its worktree is usable and how many sessions it holds. Pure, so the
// dialog and the sidebar's row action share one rule. The Picker step's model (Recent, groups, filter,
// pinned selection, arrow keys) is pure too, so the component only draws it.
import type { ConnectionState, Daemon, DaemonId, Location, LocationId, Project, Snapshot } from "@micold/protocol";
import type { Translator } from "../../i18n/translator";
import { isStale } from "../platform/sidebar/store";
import { locationTitle } from "../workspaces/worktreeLabel";

export interface WorktreeChoice {
  location: Location;
  project: Project;
  daemonId: DaemonId;
  /** Its daemon is online and the view of it is fresh: an action on it can be sent. */
  live: boolean;
  /** Its worktree is on disk: not missing or prunable (a locked one is usable). */
  usable: boolean;
  /** The sessions in it now. */
  sessions: number;
}

/** A worktree a session can start in: missing and prunable ones cannot hold one. */
export function isUsable(location: Pick<Location, "status">): boolean {
  return location.status !== "missing" && location.status !== "prunable";
}

/** Every location whose project is listed, in feed order. */
export function worktreeChoices(snapshot: Snapshot, connection: ConnectionState): WorktreeChoice[] {
  const live = new Set(snapshot.daemons.filter((d) => d.status === "online" && !isStale(d.status, connection)).map((d) => d.id));
  const counts = new Map<string, number>();
  for (const s of snapshot.sessions) counts.set(s.locationId, (counts.get(s.locationId) ?? 0) + 1);
  return snapshot.locations.flatMap((location) => {
    const project = snapshot.projects.find((p) => p.id === location.projectId);
    if (!project) return [];
    return [{ location, project, daemonId: project.daemonId, live: live.has(project.daemonId), usable: isUsable(location), sessions: counts.get(location.id) ?? 0 }];
  });
}

/** One row of the Picker: a listed worktree, or the selected one that is gone and stays as "unavailable". */
export type PickerEntry =
  | { kind: "choice"; choice: WorktreeChoice; selectable: boolean }
  | { kind: "pinned"; locationId: LocationId; project?: Project; location?: Location; sessions?: number };

export interface PickerGroup {
  project: Project;
  daemonName: string;
  rows: PickerEntry[];
}

export interface PickerModel {
  /** The Recent group's one row, shown first. */
  recent?: PickerEntry;
  groups: PickerGroup[];
  selected?: LocationId;
  /** The selected row is listed only because it is selected, not because the query matches it. */
  selectedMatches: boolean;
  /** Why no row can be picked: no live daemon, no usable worktree, or the query matches none. */
  empty: "none" | "no-usable" | "no-match" | undefined;
}

export interface PickerInput {
  /** Every worktree, live or not: a pinned one is looked up among them. */
  choices: readonly WorktreeChoice[];
  daemons: readonly Pick<Daemon, "id" | "name">[];
  /** The worktree the user picked, or the preselected one. */
  picked?: LocationId;
  /** The selected worktree (the drawer's) and the open session's: the candidates for Recent. */
  preferred?: LocationId;
  open?: LocationId;
  query: string;
  t: Translator["t"];
}

/** Whether a worktree's project, worktree or branch name contains the query, ignoring case. */
export function filterChoices(choices: readonly WorktreeChoice[], query: string, t: Translator["t"]): WorktreeChoice[] {
  const q = query.trim().toLowerCase();
  return choices.filter(({ project, location }) => q === "" || [project.name, location.name, locationTitle(location, t), location.branch].some((name) => name.toLowerCase().includes(q)));
}

const usableLive = (c: WorktreeChoice) => c.live && c.usable;

/** What is checked at first: the selected worktree, else the open session's, else the first live usable one. */
export function preselection(choices: readonly WorktreeChoice[], preferred: LocationId | undefined, open: LocationId | undefined): LocationId | undefined {
  const first = [preferred, open].map((id) => choices.find((c) => c.location.id === id)).find((c) => c && usableLive(c));
  return (first ?? choices.find(usableLive))?.location.id;
}

/** The picker's rows (2310 FR-005 to FR-008). */
export function pickerModel({ choices, daemons, picked, preferred, open, query, t }: PickerInput): PickerModel {
  const live = choices.filter((c) => c.live);
  const matches = new Set(filterChoices(live, query, t));
  // The selected row stays listed whatever the query says, so Next goes where the user sees.
  const listed = live.filter((c) => matches.has(c) || c.location.id === picked);
  const asEntry = (choice: WorktreeChoice): PickerEntry => ({ kind: "choice", choice, selectable: choice.usable });
  // The selected row that is gone stays, pinned, until another is picked; it wins over the query.
  const gone = picked !== undefined && !live.some((c) => c.location.id === picked) ? choices.find((c) => c.location.id === picked) ?? null : undefined;
  const pinned: PickerEntry | undefined = gone === undefined ? undefined : gone === null ? { kind: "pinned", locationId: picked! } : { kind: "pinned", locationId: gone.location.id, project: gone.project, location: gone.location, sessions: gone.sessions };
  // Recent is chosen before the query narrows the list, so typing never swaps it for another worktree: it
  // is shown while it is listed, and hidden while the query does not match it.
  const candidate = [preferred, open].map((id) => live.find((c) => c.location.id === id)).find((c) => c);
  const recentChoice = pinned || !candidate || !listed.includes(candidate) ? undefined : candidate;
  const groups: PickerGroup[] = [];
  for (const choice of listed) {
    if (choice === recentChoice) continue;
    let group = groups.find((g) => g.project.id === choice.project.id);
    if (!group) {
      group = { project: choice.project, daemonName: daemons.find((d) => d.id === choice.daemonId)?.name ?? choice.daemonId, rows: [] };
      groups.push(group);
    }
    group.rows.push(asEntry(choice));
  }
  const empty = live.length === 0 ? "none" : !live.some((c) => c.usable) ? "no-usable" : query.trim() !== "" && matches.size === 0 ? "no-match" : undefined;
  const selectedChoice = listed.find((c) => c.location.id === picked);
  return { recent: pinned ?? (recentChoice ? asEntry(recentChoice) : undefined), groups, selected: picked, selectedMatches: !selectedChoice || matches.has(selectedChoice), empty };
}

/** The selectable rows in display order, Recent first; the selected row the query does not match is not one. */
function selectableIds(model: PickerModel): LocationId[] {
  return [model.recent, ...model.groups.flatMap((g) => g.rows)].flatMap((e) => (e?.kind === "choice" && e.selectable && (model.selectedMatches || e.choice.location.id !== model.selected) ? [e.choice.location.id] : []));
}

/** The row an arrow key selects: the next (+1) or previous (-1) selectable one, wrapping; none when no row is selectable. */
export function moveSelection(model: PickerModel, delta: 1 | -1): LocationId | undefined {
  const ids = selectableIds(model);
  const at = model.selected === undefined ? -1 : ids.indexOf(model.selected);
  if (at < 0) return delta > 0 ? ids[0] : ids.at(-1);
  return ids[(at + delta + ids.length) % ids.length];
}

/**
 * The project "+ New worktree…" is for: the selected worktree's, else the only live project (2310 R6), else
 * the first of `fallbacks` (the Recent candidates) that is live, so a pinned unavailable pick leaves the link.
 */
export function newWorktreeProject(live: readonly WorktreeChoice[], selected: LocationId | undefined, fallbacks: readonly (LocationId | undefined)[] = []): Project | undefined {
  const projects = new Map(live.map((c) => [c.project.id, c.project]));
  const of = (id: LocationId | undefined) => live.find((c) => c.location.id === id)?.project;
  return of(selected) ?? (projects.size === 1 ? [...projects.values()][0] : fallbacks.map(of).find((p) => p));
}
