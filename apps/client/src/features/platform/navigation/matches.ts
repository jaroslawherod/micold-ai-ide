// Quick switcher entries (#2061 US4 scenario 2, FR-040): every session of the snapshot in sidebar
// order, each matched by every typed word against its project, worktree and session names.
import type { Location, Session, Snapshot } from "@micold/protocol";
import { buildTree, worktreesInOrder } from "../sidebar/tree";

export interface SwitcherEntry {
  session: Session;
  /** "[daemon / ]project / worktree / session", as listed. */
  label: string;
}

/** With more than one daemon, each label starts with its daemon's name, so equal names stay apart. */
export function switcherEntries(
  snapshot: Snapshot,
  sessionName: (session: Session) => string,
  worktreeName: (location: Location) => string = (l) => l.name,
): SwitcherEntry[] {
  const prefix = (name: string) => (buildTree(snapshot).length > 1 ? `${name} / ` : "");
  // The tree's order (2174 FR-018): Alt+Up/Down step through sessions as the sidebar lists them.
  return worktreesInOrder(snapshot).flatMap((w) =>
    w.sessions.map(({ session }) => ({ session, label: `${prefix(w.daemon.name)}${w.project.name} / ${worktreeName(w.row.location)} / ${sessionName(session)}` })),
  );
}

/** The entries whose label holds every whitespace-separated word of `query`, case-insensitively. */
export function filterEntries(entries: SwitcherEntry[], query: string): SwitcherEntry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return entries.filter((e) => {
    const label = e.label.toLowerCase();
    return words.every((w) => label.includes(w));
  });
}

/**
 * The session after (`step` 1) or before (`step` -1) `open` in sidebar order (#2061 T089); from the
 * Overview, the first or the last. None past either end.
 */
export function neighbourSession(snapshot: Snapshot, open: Session["id"] | undefined, step: 1 | -1): Session["id"] | undefined {
  const ids = switcherEntries(snapshot, (s) => s.name).map((e) => e.session.id);
  const at = open === undefined ? -1 : ids.indexOf(open);
  if (at < 0) return step === 1 ? ids[0] : ids[ids.length - 1];
  return ids[at + step];
}

/** The open session's place: "[daemon / ]project / worktree" (#2061 T090). */
export function breadcrumb(snapshot: Snapshot, open: Session["id"], worktreeName?: (location: Location) => string): string | undefined {
  const entry = switcherEntries(snapshot, () => "", worktreeName).find((e) => e.session.id === open);
  return entry?.label.replace(/ \/ $/, "");
}
