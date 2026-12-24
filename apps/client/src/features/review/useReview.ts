// A location's review comments and reviewed marks in the Changes view (#2061 M5f1, plan.md *M5f
// design*): read when the view opens and on Refresh; every write answers the entry the daemon holds
// after it, which replaces the one held here. Writes run one at a time; a refused one keeps the entry
// and names its reason. Each read and write carries a token, so the answer of a location the user has
// left, or of a read a later read or write replaced, is dropped. The entry holds every source's
// comments and marks; with `pr` the writes are that pull request's (#2061 M5f2), else the working tree's.
import { useCallback, useEffect, useRef, useState } from "react";
import type { Location, Project, ReviewEdit, ReviewEntry, ReviewPrAnchor } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import type { CommentLine } from "./LineComments";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";

export type EntryState = { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; entry: ReviewEntry };

export interface Review {
  state: EntryState;
  /** The pull request the writes are on; absent: the working tree. */
  pr?: number;
  /** A write is running: another is not sent until it answers. */
  busy: boolean;
  /** Why the last write was refused; cleared by the next write. */
  error?: MessageId;
  /** Each write resolves true once the entry read after it is held, false when it was refused or not sent. */
  /** `anchor`: the pull request head the line was read at; needed (and only taken) with `pr`. */
  add: (path: string, at: CommentLine, text: string, anchor?: ReviewPrAnchor) => Promise<boolean>;
  setText: (id: string, text: string) => Promise<boolean>;
  remove: (id: string) => Promise<boolean>;
  setReviewed: (path: string, reviewed: boolean) => Promise<boolean>;
  /** Types the source's drafts into the location's session. */
  send: () => Promise<boolean>;
  clearSent: () => Promise<boolean>;
  /** Marks a sent comment applied or answered by hand (#2061 M5f3); `note` is the reply, needed for answered. */
  mark: (id: string, outcome: "applied" | "answered", note: string) => Promise<boolean>;
  /** Discards the drafts of one source: pull request `pr`, or the working tree when absent. */
  discardPending: (pr?: number) => Promise<boolean>;
  refresh: () => void;
}

/** How often the entry is read again while a send runs. */
export const SENDING_POLL_MS = 2000;

export function useReview(project: Project, location: Location, pr?: number): Review {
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
  // The source shown now: a write's refusal is shown only while its source still is.
  const source = useRef(pr);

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
  // Another source's refusal does not belong beside this one's drafts. The source is recorded once
  // committed, so a render React throws away does not hide the shown source's refusal.
  useEffect(() => {
    source.current = pr;
    setError(undefined);
  }, [pr]);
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
      const from = source.current;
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
        if (token.current === mine && source.current === from) setError(errorKeyOf(err));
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
  const add = useCallback(
    (path: string, at: CommentLine, text: string, anchor?: ReviewPrAnchor) => {
      const change: ReviewEdit = { kind: "add", path, side: at.side, start: at.range?.start ?? at.line, end: at.line, quote: at.range?.quote ?? [at.text], text };
      if (pr === undefined) return edit(change);
      // A pull request's comment names the head its line was read at: without one it is not written.
      if (anchor?.number !== pr) {
        setError("review.comment.noHead");
        return Promise.resolve(false);
      }
      return edit({ ...change, pr: anchor });
    },
    [edit, pr],
  );
  const setText = useCallback((id: string, text: string) => edit({ kind: "set_text", id, text }), [edit]);
  const remove = useCallback((id: string) => edit({ kind: "delete", id }), [edit]);
  // The working tree's calls carry no `pr` at all, as before pull requests were reviewed here.
  const clearSent = useCallback(() => edit(pr === undefined ? { kind: "clear_sent" } : { kind: "clear_sent", pr }), [edit, pr]);
  const mark = useCallback((id: string, outcome: "applied" | "answered", note: string) => edit({ kind: "mark", id, outcome, note }), [edit]);
  const discardPending = useCallback((from?: number) => edit(from === undefined ? { kind: "discard_pending" } : { kind: "discard_pending", pr: from }), [edit]);
  const setReviewed = useCallback(
    (path: string, reviewed: boolean) =>
      write(() => (pr === undefined ? orchestrator.setReviewed(daemonId, projectId, locationId, path, reviewed) : orchestrator.setReviewed(daemonId, projectId, locationId, path, reviewed, pr))),
    [write, orchestrator, daemonId, projectId, locationId, pr],
  );
  const send = useCallback(
    () => write(() => (pr === undefined ? orchestrator.sendReview(daemonId, projectId, locationId) : orchestrator.sendReview(daemonId, projectId, locationId, pr))),
    [write, orchestrator, daemonId, projectId, locationId, pr],
  );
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
  return { state, pr, busy, error, add, setText, remove, setReviewed, send, clearSent, mark, discardPending, refresh };
}
