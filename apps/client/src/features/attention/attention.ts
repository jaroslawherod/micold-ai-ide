// Sessions that need the user (#2061 T058, US3 scenario 3): flagged by the daemon when one asked
// for the user while no window had it in view. The one open here is in view, so it is left out.
import type { Session, SessionId } from "@micold/protocol";

/** The sessions to list as needing attention, in snapshot order. */
export function attentionSessions(sessions: readonly Session[], open: SessionId | undefined): Session[] {
  return sessions.filter((s) => s.attention === true && s.id !== open);
}

/** The sessions that newly need attention since `before` and are not in view: each gets one notification. */
export function toNotify(before: ReadonlySet<SessionId>, sessions: readonly Session[], open: SessionId | undefined, hidden: boolean): Session[] {
  return sessions.filter((s) => s.attention === true && !before.has(s.id) && (s.id !== open || hidden));
}
