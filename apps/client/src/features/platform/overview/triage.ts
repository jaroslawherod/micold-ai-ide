// The Overview's triage board (2174 FR-004, data-model *Triage group*): needs you, errors, working,
// idle (stopped with idle). A worktree card sits in the group of its most urgent session; counts are
// per session. An offline daemon's sessions stay on their (stale) cards but out of the counts.
import type { ConnectionState, Session, SessionId, Snapshot } from "@micold/protocol";
import { needsYou, workersOf, type Workers } from "../../sessions/attention/attention";
import { isStale, sidebarTree, type LocationRowModel, type SessionRowModel } from "../sidebar/store";

export type TriageGroup = "needs-you" | "errors" | "working" | "idle";
/** The groups, most urgent first. */
export const TRIAGE_ORDER: readonly TriageGroup[] = ["needs-you", "errors", "working", "idle"];

export interface TriageCard {
  row: LocationRowModel;
  stale: boolean;
  group: TriageGroup;
  /** The card's session lines, most urgent first, snapshot order within a group. */
  sessions: SessionRowModel[];
}
export interface Triage {
  /** Non-empty groups in `TRIAGE_ORDER`, each with its cards in snapshot order. */
  groups: { id: TriageGroup; cards: TriageCard[] }[];
  /** Sessions per group, offline daemons' left out. */
  counts: Record<TriageGroup, number>;
  /** The needs-you sessions in board order (group cards, then lines), offline daemons' left out. */
  needsYou: Session[];
  /** Sessions of offline daemons, left out of the counts. */
  offline: number;
  /** The workers the groups were told with, so that a filter lists what its count says (3075). */
  workers: Workers;
}

/** The group a session belongs in. */
export function triageGroup(s: Session, open: SessionId | undefined, workers?: Workers): TriageGroup {
  if (needsYou(s, open, workers)) return "needs-you";
  if (s.state === "error") return "errors";
  if (s.state === "working") return "working";
  return "idle";
}

const rank = (g: TriageGroup) => TRIAGE_ORDER.indexOf(g);
const boards = new WeakMap<Snapshot, Map<string, Triage>>();

/** The board for a snapshot, memoised per snapshot, open session and connection state. */
export function triage(snapshot: Snapshot, connection: ConnectionState, open: SessionId | undefined): Triage {
  const key = `${connection.kind}|${open ?? ""}`;
  let cached = boards.get(snapshot);
  const hit = cached?.get(key);
  if (hit) return hit;
  const counts: Record<TriageGroup, number> = { "needs-you": 0, errors: 0, working: 0, idle: 0 };
  const byGroup = new Map<TriageGroup, TriageCard[]>(TRIAGE_ORDER.map((g) => [g, []]));
  let offline = 0;
  const workers = workersOf(snapshot.children);
  for (const d of sidebarTree(snapshot)) {
    const stale = isStale(d.daemon.status, connection);
    const counted = d.daemon.status !== "offline";
    for (const p of d.projects) {
      for (const row of p.locations) {
        if (row.sessions.length === 0) continue;
        const lines = row.sessions.map((r) => ({ r, g: triageGroup(r.session, open, workers) }));
        for (const { g } of lines) {
          if (counted) counts[g] += 1;
          else offline += 1;
        }
        // A stable sort keeps snapshot order within a group.
        lines.sort((a, b) => rank(a.g) - rank(b.g));
        const group = lines[0]!.g;
        byGroup.get(group)!.push({ row, stale, group, sessions: lines.map((l) => l.r) });
      }
    }
  }
  const groups = TRIAGE_ORDER.flatMap((id) => {
    const cards = byGroup.get(id)!;
    return cards.length ? [{ id, cards }] : [];
  });
  const offlineIds = new Set(snapshot.daemons.filter((d) => d.status === "offline").map((d) => d.id));
  const attention = groups
    .flatMap((g) => g.cards)
    .filter((c) => !offlineIds.has(c.row.project.daemonId))
    .flatMap((c) => c.sessions.map((r) => r.session).filter((s) => needsYou(s, open, workers)));
  const board: Triage = { groups, counts, needsYou: attention, offline, workers };
  if (!cached) {
    cached = new Map();
    boards.set(snapshot, cached);
  }
  cached.set(key, board);
  return board;
}

/** What All sessions' filters choose (3069 FR-004). */
export type SessionFilter = "all" | TriageGroup;
export const SESSION_FILTERS: readonly SessionFilter[] = ["all", ...TRIAGE_ORDER];

/** The counted sessions of all groups. */
export const sessionTotal = (board: Triage): number => TRIAGE_ORDER.reduce((sum, g) => sum + board.counts[g], 0);

/** The board with the chosen group's sessions alone, on their cards: an offline daemon's too, which stays
 * out of the counts. */
export function filterTriage(board: Triage, filter: SessionFilter, open: SessionId | undefined): Triage {
  if (filter === "all") return board;
  const cards = board.groups
    .flatMap((g) => g.cards)
    .flatMap((card) => {
      const sessions = card.sessions.filter((r) => triageGroup(r.session, open, board.workers) === filter);
      return sessions.length ? [{ ...card, group: filter, sessions }] : [];
    });
  return { ...board, groups: cards.length ? [{ id: filter, cards }] : [] };
}
