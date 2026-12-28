// The run's status as the top bar names it (2296 FR-004, 3069 FR-023). Pure; the first that holds wins.
import type { TranscriptConnection } from "./stream";

export type RunStatus = "disconnected" | "needsAnswer" | "ended" | "running" | "idle";

export function runStatus({ connected, connection, pendingPrompts, working }: { connected: boolean; connection: TranscriptConnection; pendingPrompts: number; working: boolean }): RunStatus {
  if (!connected || connection === "disconnected" || connection === "refused") return "disconnected";
  if (pendingPrompts > 0) return "needsAnswer";
  if (connection === "closed") return "ended";
  // A turn is in progress only while the session reports `working` (BUG-2514).
  return working ? "running" : "idle";
}

/** A run's status as the bar's state mark: a glyph and a tone, never colour alone. None pulses (#3104):
 * WebKit without a GPU repaints the whole window on every frame of an animation in the bar. */
export const RUN_MARK: Record<RunStatus, { glyph: string; tone: "muted" | "attention" | "success" | "error" }> = {
  running: { glyph: "●", tone: "success" },
  idle: { glyph: "○", tone: "muted" },
  needsAnswer: { glyph: "◆", tone: "attention" },
  ended: { glyph: "✓", tone: "muted" },
  disconnected: { glyph: "✕", tone: "error" },
};
