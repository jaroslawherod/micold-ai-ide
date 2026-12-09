// The run's status as the header's pill names it (2296 FR-004). Pure; the first that holds wins.
import type { TranscriptConnection } from "./stream";

export type RunStatus = "disconnected" | "needsAnswer" | "ended" | "running";

export function runStatus({ connected, connection, pendingPrompts }: { connected: boolean; connection: TranscriptConnection; pendingPrompts: number }): RunStatus {
  if (!connected || connection === "disconnected" || connection === "refused") return "disconnected";
  if (pendingPrompts > 0) return "needsAnswer";
  if (connection === "closed") return "ended";
  return "running";
}
