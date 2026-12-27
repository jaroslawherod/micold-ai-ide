// A session's state (FR-011): the session states' mapping onto the kit's StateMark. Working pulses.
import React from "react";
import { assertNever, type SessionState } from "@micold/protocol";
import { useT } from "../i18n/IntlProvider";
import type { MessageId } from "../i18n/catalog";
import { StateMark } from "./StateMark";

const GLYPH: Record<SessionState, string> = { working: "●", waiting: "◆", idle: "○", error: "✕", stopped: "■" };

/** The message naming a state. */
export function stateLabel(state: SessionState): MessageId {
  switch (state) {
    case "working":
      return "state.working";
    case "waiting":
      return "state.waiting";
    case "idle":
      return "state.idle";
    case "error":
      return "state.error";
    case "stopped":
      return "state.stopped";
    default:
      return assertNever(state);
  }
}

/** A state as a mark: its glyph, tone, pulse and the message naming it. */
export function sessionMark(state: SessionState) {
  return { glyph: GLYPH[state], label: stateLabel(state), tone: state === "error" ? ("error" as const) : state === "waiting" ? ("attention" as const) : ("muted" as const), pulse: state === "working" };
}

export function StateIndicator({ state }: { state: SessionState }) {
  const t = useT();
  const mark = sessionMark(state);
  return <StateMark testID="state-indicator" glyph={mark.glyph} label={t(mark.label)} tone={mark.tone} pulse={mark.pulse} />;
}
