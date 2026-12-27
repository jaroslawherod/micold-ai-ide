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

export function StateIndicator({ state }: { state: SessionState }) {
  const t = useT();
  const tone = state === "error" ? "error" : state === "waiting" ? "attention" : "muted";
  return <StateMark testID="state-indicator" glyph={GLYPH[state]} label={t(stateLabel(state))} tone={tone} pulse={state === "working"} />;
}
