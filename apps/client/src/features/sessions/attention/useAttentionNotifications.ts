// One browser notification for each session that newly needs the user and is not in view (#2061 T058), on the
// page that uses it: the sidebar's attention list, and the coordinator desk (#2989).
import { useEffect, useRef } from "react";
import type { SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { pageHidden, showNotification } from "../../../platform/notify";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { sessionLabel } from "../label";
import { marked, toNotify, workersOf } from "./attention";

/** `open` is the session in view, if any; a pressed notification opens its session. */
export function useAttentionNotifications(open: SessionId | undefined, onOpenSession: ((id: SessionId) => void) | undefined): void {
  const t = useT();
  const sessions = useSnapshot((s) => s.snapshot?.sessions);
  const children = useSnapshot((s) => s.snapshot?.children);
  const flagged = useRef<Set<SessionId> | null>(null);
  const openSession = useRef(onOpenSession);
  openSession.current = onOpenSession;
  useEffect(() => {
    if (!sessions) return;
    const workers = workersOf(children);
    const now = new Set(sessions.filter((s) => marked(s, workers.get(s.id))).map((s) => s.id));
    // The first snapshot sets the baseline: sessions flagged before this page loaded are listed, not notified.
    if (flagged.current) {
      for (const s of toNotify(flagged.current, sessions, open, pageHidden(), workers)) {
        showNotification(t("attention.notifyTitle"), t("attention.notifyBody", { name: sessionLabel(s, t) }), () => openSession.current?.(s.id));
      }
    }
    flagged.current = now;
  }, [sessions, children, open, t]);
}
