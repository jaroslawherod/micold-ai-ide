// A location's review comments and reviewed marks in the Changes view (#2061 M5f1, plan.md *M5f
// design*): read when the view opens and on Refresh; every write answers the entry the daemon holds
// after it, which replaces the one held here. Writes run one at a time; a refused one keeps the entry
// and names its reason. Each read and write carries a token, so the answer of a location the user has
// left, or of a read a later read or write replaced, is dropped. M5f1 covers the working tree only.
import { useCallback, useEffect, useRef, useState } from "react";
import type { Location, Project, ReviewEdit, ReviewEntry } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import type { CommentLine } from "../../components/LineComments";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";

export type EntryState = { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; entry: ReviewEntry };

export interface Review {
  state: EntryState;
  /** A write is running: another is not sent until it answers. */
  busy: boolean;
  /** Why the last write was refused; cleared by the next write. */
  error?: MessageId;
  /** Each write resolves true once the entry read after it is held, false when it was refused or not sent. */
  add: (path: string, at: CommentLine, text: string) => Promise<boolean>;
  setText: (id: string, text: string) => Promise<boolean>;
  remove: (id: string) => Promise<boolean>;
  setReviewed: (path: string, reviewed: boolean) => Promise<boolean>;
  /** Types the working tree's drafts into the location's session. */
  send: () => Promise<boolean>;
  clearSent: () => Promise<boolean>;
  refresh: () => void;
}

/** How often the entry is read again while a send runs. */
export const SENDING_POLL_MS = 2000;

export function useReview(project: Project, location: Location): Review {
  const { orchestrator } = useApi();
  const [state, setState] = useState<EntryState>({ kind: "loading" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<MessageId | undefined>(undefined);
  // The latest read or write: only its answer is applied.
  const token = useRef(0);
  // The token of the write that runs, if one does; a location change forgets it.
  const running = useRef<number | undefined>(undefined);
  // A Refresh asked for while a write ran: read once it answers.
  const pending = useRef(false);
  const { daemonId, id: projectId } = project;
  const locationId = location.id;

  // A read is on its way: the sending poll waits for it rather than replacing it.
  const reading = useRef(false);
  const read = useCallback(() => {
    const mine = ++token.current;
    reading.current = true;
    orchestrator.getReview(daemonId, projectId, locationId).then(
      (entry) => {
        if (token.current !== mine) return;
        reading.current = false;
        setState({ kind: "ready", entry });
      },
      (err: unknown) => {
        if (token.current !== mine) return;
        reading.current = false;
        // A failed Refresh keeps the entry read before it on screen.
        setState((was) => (was.kind === "ready" ? was : { kind: "failed", reason: errorKeyOf(err) }));
      },
    );
  }, [orchestrator, daemonId, projectId, locationId]);

  // A location change starts afresh: a write still running there no longer owns the busy state.
  useEffect(() => {
    setState({ kind: "loading" });
    setError(undefined);
    setBusy(false);
    running.current = undefined;
    pending.current = false;
  }, [daemonId, projectId, locationId]);
  useEffect(() => {
    read();
    return () => {
      token.current++;
      reading.current = false;
    };
  }, [read]);

  const write = useCallback(
    async (call: () => Promise<ReviewEntry>): Promise<boolean> => {
      if (running.current !== undefined) return false;
      const mine = ++token.current;
      // A read on its way is dropped by this write's token: it no longer holds the sending poll back.
      reading.current = false;
      running.current = mine;
      setBusy(true);
      setError(undefined);
      try {
        const entry = await call();
        if (token.current === mine) setState({ kind: "ready", entry });
        return token.current === mine;
      } catch (err: unknown) {
        if (token.current === mine) setError(errorKeyOf(err));
        return false;
      } finally {
        // A write of a location the user has left no longer owns the busy state.
        if (running.current === mine) {
          running.current = undefined;
          setBusy(false);
          if (pending.current) {
            pending.current = false;
            read();
          }
        }
      }
    },
    [read],
  );

  const edit = useCallback((change: ReviewEdit) => write(() => orchestrator.editReview(daemonId, projectId, locationId, change)), [write, orchestrator, daemonId, projectId, locationId]);
  const add = useCallback((path: string, at: CommentLine, text: string) => edit({ kind: "add", path, side: at.side, start: at.line, end: at.line, quote: [at.text], text }), [edit]);
  const setText = useCallback((id: string, text: string) => edit({ kind: "set_text", id, text }), [edit]);
  const remove = useCallback((id: string) => edit({ kind: "delete", id }), [edit]);
  const clearSent = useCallback(() => edit({ kind: "clear_sent" }), [edit]);
  const setReviewed = useCallback(
    (path: string, reviewed: boolean) => write(() => orchestrator.setReviewed(daemonId, projectId, locationId, path, reviewed)),
    [write, orchestrator, daemonId, projectId, locationId],
  );
  const send = useCallback(() => write(() => orchestrator.sendReview(daemonId, projectId, locationId)), [write, orchestrator, daemonId, projectId, locationId]);
  const refresh = useCallback(() => {
    // A read started while a write runs would replace the write's answer with an older one: it
    // waits for the write instead.
    if (running.current === undefined) read();
    else pending.current = true;
  }, [read]);
  // While the daemon types a send (this client's or another's), read again until it is done.
  const sending = state.kind === "ready" && state.entry.sending;
  useEffect(() => {
    if (!sending) return;
    const timer = setInterval(() => {
      if (running.current === undefined && !reading.current) read();
    }, SENDING_POLL_MS);
    return () => clearInterval(timer);
  }, [sending, read]);
  return { state, busy, error, add, setText, remove, setReviewed, send, clearSent, refresh };
}
