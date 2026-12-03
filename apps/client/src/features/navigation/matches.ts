// Quick switcher entries (#2061 US4 scenario 2, FR-040): every session of the snapshot in sidebar
// order, each matched by every typed word against its project, worktree and session names.
import type { Session, Snapshot } from "@micold/protocol";
import { sidebarTree } from "../sidebar/store";

export interface SwitcherEntry {
  session: Session;
  /** "[daemon / ]project / worktree / session", as listed. */
  label: string;
}

/** With more than one daemon, each label starts with its daemon's name, so equal names stay apart. */
export function switcherEntries(snapshot: Snapshot, sessionName: (session: Session) => string): SwitcherEntry[] {
  const tree = sidebarTree(snapshot);
  const prefix = (name: string) => (tree.length > 1 ? `${name} / ` : "");
  return tree.flatMap((d) =>
    d.projects.flatMap((p) =>
      p.locations.flatMap((l) =>
        l.sessions.map(({ session }) => ({ session, label: `${prefix(d.daemon.name)}${p.project.name} / ${l.location.name} / ${sessionName(session)}` })),
      ),
    ),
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
export function breadcrumb(snapshot: Snapshot, open: Session["id"]): string | undefined {
  const entry = switcherEntries(snapshot, () => "").find((e) => e.session.id === open);
  return entry?.label.replace(/ \/ $/, "");
}
