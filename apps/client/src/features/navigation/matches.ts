// Quick switcher entries (#2061 US4 scenario 2, FR-040): every session of the snapshot in sidebar
// order, each matched by every typed word against its project, worktree and session names.
import type { Session, Snapshot } from "@micold/protocol";
import { sidebarTree } from "../sidebar/store";

export interface SwitcherEntry {
  session: Session;
  /** "project / worktree / session", as listed. */
  label: string;
}

export function switcherEntries(snapshot: Snapshot, sessionName: (session: Session) => string): SwitcherEntry[] {
  return sidebarTree(snapshot).flatMap((d) =>
    d.projects.flatMap((p) =>
      p.locations.flatMap((l) =>
        l.sessions.map(({ session }) => ({ session, label: `${p.project.name} / ${l.location.name} / ${sessionName(session)}` })),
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
