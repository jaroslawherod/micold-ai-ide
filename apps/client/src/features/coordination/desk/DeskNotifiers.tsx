// The browser notifications the main screen raises (#2989 FR-014): a question of a coordinator, a session that
// needs the user, and a setup run that failed. It shows nothing but the Setup dialog a failure's press opens.
import React from "react";
import type { CoordinatorView, SessionId } from "@micold/protocol";
import { useChangingState } from "../../../platform/api/useMayChange";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import type { ProjectGroup } from "../../platform/sidebar/store";
import { useAttentionNotifications } from "../../sessions/attention/useAttentionNotifications";
import { ProjectSetupDialog } from "../../workspaces/setup/ProjectSetupDialog";
import { SetupNotifier } from "../../workspaces/setup/SetupNotifier";
import { QuestionNotifier } from "../QuestionNotifier";
import { openCoordinator } from "./address";

export function DeskNotifiers({ shown, onOpenSession }: { /** The coordinator on the desk: its session is in view. */ shown: CoordinatorView | undefined; onOpenSession(id: SessionId): void }) {
  const coordinators = useSnapshot((s) => s.snapshot?.coordinators);
  const [setup, setSetup] = useChangingState<ProjectGroup | null>(null);
  useAttentionNotifications(shown?.runtime.session as SessionId | undefined, (id) => {
    // A coordinator's own session is read on the desk.
    const own = coordinators?.find((c) => c.runtime.session === id);
    if (!own) onOpenSession(id);
    else if (own.id !== shown?.id) openCoordinator(own.id);
  });
  return (
    <>
      <QuestionNotifier />
      <SetupNotifier onOpen={setSetup} />
      {setup ? <ProjectSetupDialog project={setup.project} locations={setup.locations.map((l) => l.location)} onDismiss={() => setSetup(null)} /> : null}
    </>
  );
}
