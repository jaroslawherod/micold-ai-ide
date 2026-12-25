// The New session dialog with the flow its "+ New worktree…" link starts (2310 FR-009, research R6), for
// the hosts that open it from the drawer or a shortcut (the home page, Settings): the new-worktree dialog
// replaces the session dialog, and the worktree it creates opens the session dialog again on Details,
// with the daemon's first prompt, as the sidebar does.
import React, { useState } from "react";
import type { LocationId, Project, SessionId } from "@micold/protocol";
import { NewWorktreeDialog } from "../workspaces/NewWorktreeDialog";
import { NewSessionDialog, type FirstPromptSource } from "./NewSessionDialog";

type Stage = { kind: "picker" } | { kind: "new-worktree"; project: Project } | { kind: "details"; location: LocationId; firstPrompt: FirstPromptSource };

export interface NewSessionHostProps {
  preferredLocationId?: LocationId;
  openSession?: SessionId;
  onDismiss(): void;
  onCreated(id: SessionId): void;
}

export function NewSessionHost({ preferredLocationId, openSession, onDismiss, onCreated }: NewSessionHostProps) {
  const [stage, setStage] = useState<Stage>({ kind: "picker" });
  if (stage.kind === "new-worktree") {
    const { project } = stage;
    return (
      <NewWorktreeDialog
        project={project}
        onDismiss={onDismiss}
        onCreated={(location, issueTitle, issueBody) =>
          setStage({ kind: "details", location, firstPrompt: { daemon: project.daemonId, project: project.id, issueTitle, issueBody } })
        }
      />
    );
  }
  return (
    <NewSessionDialog
      visible
      locationId={stage.kind === "details" ? stage.location : undefined}
      firstPrompt={stage.kind === "details" ? stage.firstPrompt : undefined}
      preferredLocationId={preferredLocationId}
      openSession={openSession}
      onNewWorktree={(project) => setStage({ kind: "new-worktree", project })}
      onDismiss={onDismiss}
      onCreated={onCreated}
    />
  );
}
