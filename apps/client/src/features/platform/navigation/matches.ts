// Every session of the snapshot in sidebar order, with its place (#2061): what the next and previous
// session and the open session's path are read from.
import type { Location, Session, Snapshot } from "@micold/protocol";
import { buildTree, worktreesInOrder } from "../sidebar/tree";

export interface SessionEntry {
  session: Session;
  /** "[daemon / ]project / worktree / session", as listed. */
  label: string;
}

/** With more than one daemon, each label starts with its daemon's name, so equal names stay apart. */
export function sessionEntries(
  snapshot: Snapshot,
  sessionName: (session: Session) => string,
  worktreeName: (location: Location) => string = (l) => l.name,
): SessionEntry[] {
  const prefix = (name: string) => (buildTree(snapshot).length > 1 ? `${name} / ` : "");
  // The tree's order (2174 FR-018): Alt+Up/Down step through sessions as the sidebar lists them.
  return worktreesInOrder(snapshot).flatMap((w) =>
    w.sessions.map(({ session }) => ({ session, label: `${prefix(w.daemon.name)}${w.project.name} / ${worktreeName(w.row.location)} / ${sessionName(session)}` })),
  );
}

/**
 * The session after (`step` 1) or before (`step` -1) `open` in sidebar order (#2061 T089); from the
 * Overview, the first or the last. None past either end.
 */
export function neighbourSession(snapshot: Snapshot, open: Session["id"] | undefined, step: 1 | -1): Session["id"] | undefined {
  const ids = sessionEntries(snapshot, (s) => s.name).map((e) => e.session.id);
  const at = open === undefined ? -1 : ids.indexOf(open);
  if (at < 0) return step === 1 ? ids[0] : ids[ids.length - 1];
  return ids[at + step];
}

/** The open session's place: "[daemon / ]project / worktree" (#2061 T090). */
export function breadcrumb(snapshot: Snapshot, open: Session["id"], worktreeName?: (location: Location) => string): string | undefined {
  const entry = sessionEntries(snapshot, () => "", worktreeName).find((e) => e.session.id === open);
  return entry?.label.replace(/ \/ $/, "");
}
