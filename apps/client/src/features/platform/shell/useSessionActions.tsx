// What a page with the app shell offers for sessions whatever it shows (#2989 FR-014): New session with
// its "no daemon" toast, and the next and previous session. "All sessions" and the
// coordinator desk share it, so the shortcuts do the same on both.
import React, { useCallback, useState, type ReactNode } from "react";
import type { LocationId, SessionId } from "@micold/protocol";
import { Snackbar } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { useChangingState } from "../../../platform/api/useMayChange";
import { onlineDaemons, useNoDaemonTitle } from "../../fleet/noDaemon";
import { NewSessionHost } from "../../sessions/NewSessionHost";
import { neighbourSession } from "../navigation/matches";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import type { AppShellProps } from "./AppShell";

export interface SessionActionsInput {
  /** The session the page shows; none on the desk. */
  open?: SessionId;
  /** A session stepped to by Alt+Up and Alt+Down. */
  onOpen(id: SessionId): void;
  /** A session created here. */
  onCreated(id: SessionId): void;
  /** The worktree New session opens on. */
  preferredLocation?: LocationId;
}

export interface SessionActions {
  /** Why New session cannot be used now; undefined while a daemon is online. */
  noDaemon: string | undefined;
  newSession(): void;
  /** The shell's shortcuts. */
  shell: Pick<AppShellProps, "onStep" | "onNewSession">;
  /** Rendered beside the shell. */
  dialogs: ReactNode;
}

export function useSessionActions({ open, onOpen, onCreated, preferredLocation }: SessionActionsInput): SessionActions {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [creating, setCreating] = useChangingState(false);
  const newSession = useCallback(() => setCreating(true), [setCreating]);
  const closeNewSession = useCallback(() => setCreating(false), [setCreating]);
  const onStep = useCallback(
    (by: 1 | -1) => {
      const next = snapshot ? neighbourSession(snapshot, open, by) : undefined;
      if (next) onOpen(next);
    },
    [snapshot, open, onOpen],
  );
  const noDaemonTitle = useNoDaemonTitle();
  const online = snapshot !== null && onlineDaemons(snapshot).length > 0;
  // Alt+N with no daemon online opens no dialog and says why (#2198 FR-009). Before the first snapshot
  // nothing is known: no toast then.
  const [noDaemonToast, setNoDaemonToast] = useState(false);
  const onNewSession = online ? newSession : () => snapshot && setNoDaemonToast(true);
  return {
    noDaemon: online ? undefined : t(noDaemonTitle),
    newSession,
    shell: { onStep, onNewSession },
    dialogs: (
      <>
        {creating ? (
          <NewSessionHost
            preferredLocationId={preferredLocation}
            openSession={open}
            onDismiss={closeNewSession}
            onCreated={(id) => {
              closeNewSession();
              onCreated(id);
            }}
          />
        ) : null}
        <Snackbar testID="no-daemon-toast" visible={noDaemonToast} onDismiss={() => setNoDaemonToast(false)} duration={5000} accessibilityLiveRegion="polite">
          {t(noDaemonTitle)}
        </Snackbar>
      </>
    ),
  };
}
