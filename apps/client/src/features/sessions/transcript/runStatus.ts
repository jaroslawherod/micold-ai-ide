// The run's status as the header's pill names it (2296 FR-004). Pure; the first that holds wins.
import type { TranscriptConnection } from "./stream";

export type RunStatus = "disconnected" | "needsAnswer" | "ended" | "running" | "idle";

export function runStatus({ connected, connection, pendingPrompts, working }: { connected: boolean; connection: TranscriptConnection; pendingPrompts: number; working: boolean }): RunStatus {
  if (!connected || connection === "disconnected" || connection === "refused") return "disconnected";
  if (pendingPrompts > 0) return "needsAnswer";
  if (connection === "closed") return "ended";
  // A turn is in progress only while the session reports `working` (BUG-2514).
  return working ? "running" : "idle";
}
