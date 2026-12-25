// Tells the orchestrator which session this window has in view (#2061 M5g1), so the daemon reads it:
// a session that needed the user stops needing them once the window with keyboard focus shows it,
// and no attention event is counted for it meanwhile. Reported only while the window has focus and
// the session's daemon is online; reported again after a lost connection; withdrawn on unmount.
import { useEffect, useState } from "react";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { onWindowFocusChange, windowFocused } from "../../../platform/focus";

/** Reports `session` of `daemon` as in view while this window has focus, `online` and the connection is up. */
export function useViewReport(daemon: DaemonId | undefined, session: SessionId, online: boolean): void {
  const { orchestrator } = useApi();
  const [focused, setFocused] = useState(windowFocused);
  const [connected, setConnected] = useState(() => orchestrator.connection.get().kind === "connected");
  useEffect(() => onWindowFocusChange(() => setFocused(windowFocused())), []);
  useEffect(() => orchestrator.connection.subscribe((s) => setConnected(s.kind === "connected")), [orchestrator]);
  useEffect(() => {
    if (!daemon || !online || !focused || !connected) return;
    // Best effort: a refused or lost report only leaves the session unread until the next one.
    void orchestrator.reportView({ daemon, session }).catch(() => {});
    return () => {
      void orchestrator.reportView(null).catch(() => {});
    };
  }, [orchestrator, daemon, session, online, focused, connected]);
}
