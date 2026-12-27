// A daemon's last reported memory state, read from the orchestrator's daemon details (#2383,
// FR-013). Read again every 30 s and when the daemon's status changes; a failed read keeps the
// last value and shows nothing new (FR-014: no error for missing memory figures).
import { useEffect, useState } from "react";
import type { DaemonId, DaemonStatus, MemorySnapshot } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";

export const MEMORY_POLL_MS = 30_000;

export function useDaemonMemory(daemon: DaemonId, status: DaemonStatus): MemorySnapshot | null {
  const { orchestrator } = useApi();
  const [memory, setMemory] = useState<MemorySnapshot | null>(null);
  useEffect(() => {
    if (status === "offline") {
      setMemory(null);
      return;
    }
    let current = true;
    const read = () =>
      orchestrator.listDaemonDetails().then(
        (rows) => current && setMemory(rows.find((r) => r.id === daemon)?.memory ?? null),
        () => {},
      );
    void read();
    const timer = setInterval(() => void read(), MEMORY_POLL_MS);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [orchestrator, daemon, status]);
  return memory;
}
