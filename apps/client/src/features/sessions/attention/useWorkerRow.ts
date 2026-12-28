// The coordinator's row of a session that is a worker (3075), for a session row that shows it.
import type { ChildRow, SessionId } from "@micold/protocol";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { workerRow } from "./attention";

export function useWorkerRow(session: SessionId): ChildRow | undefined {
  return useSnapshot((s) => workerRow(s.snapshot?.children, session));
}
