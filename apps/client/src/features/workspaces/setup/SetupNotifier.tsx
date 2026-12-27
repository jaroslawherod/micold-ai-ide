// One browser notification for each setup run that fails while the page follows it (#2061 M6a2b T218), for
// every worktree, shown or not. The sidebar and the coordinator desk (#2989) mount it; it shows nothing itself.
import React, { useEffect, useMemo, useRef } from "react";
import type { Location, Project } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useMayChange } from "../../../platform/api/useMayChange";
import { showNotification } from "../../../platform/notify";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { isStale, sidebarTree, type ProjectGroup } from "../../platform/sidebar/store";
import { worktreesInOrder } from "../../platform/sidebar/tree";
import { locationTitle } from "../worktreeLabel";
import { newFailure, type SeenFailures } from "./run";
import { useSetupRun } from "./useSetupRun";

/** `onOpen` runs when the user presses a notification, with the project as it is then. */
export function SetupNotifier({ onOpen }: { onOpen(project: ProjectGroup): void }) {
  // No setup stream is opened for a viewer (#1736 FR-004).
  const mayChange = useMayChange();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const worktrees = useMemo(() => (snapshot ? worktreesInOrder(snapshot) : []), [snapshot]);
  const open = (project: Project) => {
    const group = (snapshot ? sidebarTree(snapshot) : []).flatMap((d) => d.projects).find((p) => p.project.id === project.id);
    if (group) onOpen(group);
  };
  if (!mayChange) return null;
  return worktrees
    .filter((w) => w.daemon.status === "online" && !isStale(w.daemon.status, connection) && !w.project.clone)
    .map((w) => <Follow key={w.row.key} project={w.project} location={w.row.location} onOpen={() => open(w.project)} />);
}

function Follow({ project, location, onOpen }: { project: Project; location: Location; onOpen(): void }) {
  const t = useT();
  const view = useSetupRun({ daemon: project.daemonId, project: project.id, location: location.id });
  const seen = useRef<SeenFailures>(null);
  const latest = useRef(onOpen);
  latest.current = onOpen;
  useEffect(() => {
    const next = newFailure(seen.current, view);
    seen.current = next.seen;
    if (!next.failed) return;
    showNotification(t("setup.notifyTitle"), t("setup.notifyBody", { location: locationTitle(location, t), project: project.name }), () => latest.current());
  }, [view, t, location.name, project.name]);
  return null;
}
