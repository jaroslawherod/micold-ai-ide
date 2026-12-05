// Sessions that need the user (2174 FR-002, data-model *Needs-you set*): waiting, or flagged by the
// daemon when one asked for the user while no window had it in view. The one open here is in view,
// so it is left out. The status bar, the Overview's needs-you group and the attention list all use it.
import type { Session, SessionId } from "@micold/protocol";

/** Whether a session needs the user: waiting or flagged, and not the one open in view. */
export function needsYou(s: Session, open: SessionId | undefined): boolean {
  return (s.state === "waiting" || s.attention === true) && s.id !== open;
}

/** The sessions to list as needing attention, in snapshot order. */
export function attentionSessions(sessions: readonly Session[], open: SessionId | undefined): Session[] {
  return sessions.filter((s) => needsYou(s, open));
}

/** The sessions that newly need attention since `before` and are not in view: each gets one notification (flagged ones only). */
export function toNotify(before: ReadonlySet<SessionId>, sessions: readonly Session[], open: SessionId | undefined, hidden: boolean): Session[] {
  return sessions.filter((s) => s.attention === true && !before.has(s.id) && (s.id !== open || hidden));
}
