// What a page with the app shell offers for sessions whatever it shows (#2989 FR-014): New session with
// its "no daemon" toast, the quick switcher, and the next and previous session. "All sessions" and the
// coordinator desk share it, so the shortcuts do the same on both.
import React, { useCallback, useState, type ReactNode } from "react";
import type { LocationId, SessionId } from "@micold/protocol";
import { Snackbar } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { useChangingState } from "../../../platform/api/useMayChange";
import { NewSessionHost } from "../../sessions/NewSessionHost";
import { neighbourSession } from "../navigation/matches";
import { QuickSwitcher } from "../navigation/QuickSwitcher";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import type { AppShellProps } from "./AppShell";

export interface SessionActionsInput {
  /** The session the page shows; none on the desk. */
  open?: SessionId;
  /** A session picked in the switcher, or by Alt+Up and Alt+Down. */
  onOpen(id: SessionId): void;
  /** A session created here. */
  onCreated(id: SessionId): void;
  /** The worktree New session opens on. */
  preferredLocation?: LocationId;
}

export interface SessionActions {
  online: boolean;
  newSession(): void;
  /** The shell's shortcuts. */
  shell: Pick<AppShellProps, "onGoTo" | "onStep" | "onNewSession">;
  /** Rendered beside the shell. */
  dialogs: ReactNode;
}

export function useSessionActions({ open, onOpen, onCreated, preferredLocation }: SessionActionsInput): SessionActions {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [switcher, setSwitcher] = useState(false);
  const [creating, setCreating] = useChangingState(false);
  const onGoTo = useCallback(() => setSwitcher(true), []);
  const newSession = useCallback(() => setCreating(true), [setCreating]);
  const closeNewSession = useCallback(() => setCreating(false), [setCreating]);
  const onStep = useCallback(
    (by: 1 | -1) => {
      const next = snapshot ? neighbourSession(snapshot, open, by) : undefined;
      if (next) onOpen(next);
    },
    [snapshot, open, onOpen],
  );
  const online = snapshot?.daemons.some((d) => d.status === "online") ?? false;
  // Alt+N with no daemon online opens no dialog and says why (#2198 FR-009). Before the first snapshot
  // nothing is known: no toast then.
  const [noDaemonToast, setNoDaemonToast] = useState(false);
  const onNewSession = online ? newSession : () => snapshot && setNoDaemonToast(true);
  return {
    online,
    newSession,
    shell: { onGoTo, onStep, onNewSession },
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
        <QuickSwitcher visible={switcher} onDismiss={() => setSwitcher(false)} onOpen={onOpen} />
        <Snackbar testID="no-daemon-toast" visible={noDaemonToast} onDismiss={() => setNoDaemonToast(false)} duration={5000} accessibilityLiveRegion="polite">
          {t("session.new.noDaemon")}
        </Snackbar>
      </>
    ),
  };
}
