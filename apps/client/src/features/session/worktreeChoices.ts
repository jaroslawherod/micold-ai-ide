// The worktrees a new session can go to (2310 data-model.md): every location with its project, whether
// its daemon is live, whether its worktree is usable and how many sessions it holds. Pure, so the
// dialog and the sidebar's row action share one rule.
import type { DaemonId, Location, Project, Snapshot } from "@micold/protocol";
import { isStale } from "../sidebar/store";
import type { ConnectionState } from "@micold/protocol";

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
