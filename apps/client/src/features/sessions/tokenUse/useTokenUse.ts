// The token use of a task or a session, asked again when the feed says it changed, at most every 5 s;
// the old figures stay meanwhile (contracts/client-api.md §3).
import type { Change, TokenSubject, TokenUseView } from "@micold/protocol";
import { useCallback, useEffect, useRef } from "react";
import { useApi } from "../../../platform/api/ApiProvider";
import { useRead, type Read } from "../../../platform/api/useRead";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";

const ASK_AGAIN_MS = 5000;

const touches = (change: Change, { kind, id }: TokenSubject) =>
  change.kind === "token-use" && (kind === "task" ? change.task === id : change.session === id);

export function useTokenUse({ kind, id }: TokenSubject): Read<TokenUseView> {
  const { orchestrator } = useApi();
  const asked = useRef(0);
  const seq = useSnapshot((s) => s.snapshot?.seq);
  const ready = seq !== undefined;
  // Nothing is asked before the first snapshot: on a link straight to this page the connection is not
  // open yet, and a read then would only say that the orchestrator cannot be reached.
  const read = useRead(
    useCallback(() => {
      if (!ready) return new Promise<TokenUseView>(() => {});
      asked.current = Date.now();
      return orchestrator.getTokenUse({ kind, id }, "all");
    }, [orchestrator, ready, kind, id]),
  );
  const { reload } = read;
  const since = useRef(seq);
  since.current ??= seq;
  useEffect(() => {
    if (!ready) return;
    let due: ReturnType<typeof setTimeout> | undefined;
    const unsubscribe = orchestrator.subscribe(since.current!, (batch) => {
      if (due !== undefined || !batch.some((c) => touches(c, { kind, id }))) return;
      due = setTimeout(
        () => {
          due = undefined;
          reload();
        },
        Math.max(0, asked.current + ASK_AGAIN_MS - Date.now()),
      );
    });
    return () => {
      unsubscribe();
      clearTimeout(due);
    };
  }, [orchestrator, ready, kind, id, reload]);
  return read;
}
