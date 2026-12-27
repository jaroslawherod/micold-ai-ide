// A location's change list and the selected file's diff (#2098, FR-007, FR-008). Each read carries a
// token: an answer for a location or file the user has since left, or for a read a Refresh replaced,
// is dropped. Refresh re-reads the list (header included) and the open diff; an offline daemon
// (code `daemon_unreachable`, as `platform/api/errors.ts` keys it) keeps the last list, marked stale.
// With `pr` the source is that pull request (#2061 M5f2): its files from `listPrChanges` and a file's
// diff from `prFileDiff`, with the head the diff was read at; a source change starts afresh. The first
// list of a location or source selects its first file, so the view opens on a diff (2174 FR-030).
import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError, type ChangedFile, type ChangeList, type FileDiff, type Location, type PrChangeList, type PrHead, type Project } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";

export type ListState =
  | { kind: "loading" }
  | { kind: "failed"; reason: MessageId; offline: boolean; pr?: number }
  /** `stale`: the last list read, kept while the daemon is offline. `error`: a Refresh failed for
   *  another reason (a timeout, say); the last list stays beside its message. `pr`: the pull request
   *  the list is of, absent for the working tree (#2061 M5f3: a drawer pick waits for its source's list). */
  | { kind: "ready"; list: Listing; stale: boolean; error?: MessageId; pr?: number };
/** A location's changes, or a pull request's files (no branch or base: `"base" in list` tells them apart). */
export type Listing = ChangeList | PrChangeList;
/** `pr`: the pull request as the diff was read from it, whose head a comment is anchored on. */
export type DiffState = { kind: "idle" } | { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; diff: FileDiff; pr?: PrHead };

export interface Changes {
  list: ListState;
  selected?: ChangedFile;
  diff: DiffState;
  /** Set when a Refresh deselected a file that no longer changed: its path. */
  dropped?: string;
  refreshing: boolean;
  select: (file: ChangedFile) => void;
  /** Asks again for the selected file's diff, over the size limits. */
  showAnyway: () => void;
  refresh: () => void;
}

// What the daemon decides (contracts: `refused` with a reason) and the relay's own codes, in the
// Changes view's words; anything else falls back to the shared error text.
const REASONS: Readonly<Record<string, MessageId>> = {
  not_a_repository: "changes.reason.notARepository",
  worktree_dir_gone: "changes.reason.worktreeDirGone",
  git_failed: "changes.reason.gitFailed",
  invalid_path: "changes.reason.invalidPath",
};
// A pull request read's refusals that mean something else than for the working tree.
const PR_REASONS: Readonly<Record<string, MessageId>> = {
  github_disabled: "changes.reason.prOff",
};
const CODES: Readonly<Record<string, MessageId>> = {
  not_found: "changes.reason.notFound",
  timeout: "changes.reason.timeout",
  daemon_unreachable: "changes.reason.offline",
};

/** The Changes view's message for whatever a change read threw; `pr`: a pull request's read. */
export function changesErrorKey(err: unknown, pr = false): MessageId {
  if (err instanceof ApiError) {
    if (pr && err.code === "refused" && err.reason !== undefined && Object.hasOwn(PR_REASONS, err.reason)) return PR_REASONS[err.reason]!;
    if (err.code === "refused" && err.reason !== undefined && Object.hasOwn(REASONS, err.reason)) return REASONS[err.reason]!;
    if (Object.hasOwn(CODES, err.code)) return CODES[err.code]!;
  }
  return errorKeyOf(err);
}

const isOffline = (err: unknown) => err instanceof ApiError && err.code === "daemon_unreachable";

export function useChanges(project: Project, location: Location, pr?: number): Changes {
  const { orchestrator } = useApi();
  const [list, setList] = useState<ListState>({ kind: "loading" });
  const [selected, setSelected] = useState<ChangedFile | undefined>(undefined);
  const [diff, setDiff] = useState<DiffState>({ kind: "idle" });
  const [dropped, setDropped] = useState<string | undefined>(undefined);
  const [refreshing, setRefreshing] = useState(false);
  // The open file the user asked to see over the size limits: a Refresh asks for it the same way.
  const forced = useRef<string | undefined>(undefined);
  const listToken = useRef(0);
  const diffToken = useRef(0);
  const last = useRef<Listing | undefined>(undefined);
  const selectedRef = useRef<ChangedFile | undefined>(undefined);
  selectedRef.current = selected;
  // No list of this location or source read yet: the first one selects its first file.
  const opening = useRef(true);

  const read = useCallback(
    (file: ChangedFile, forceLarge: boolean, keep = false) => {
      const mine = ++diffToken.current;
      // A Refresh keeps the open file's diff on screen until the answer, so a review comment being
      // written under one of its lines is not thrown away (#2061 M5f1).
      setSelected(file);
      setDiff((was) => (keep && was.kind === "ready" ? was : { kind: "loading" }));
      const options = forceLarge ? { forceLarge } : undefined;
      const answer: Promise<{ diff: FileDiff; pr?: PrHead }> =
        pr === undefined
          ? orchestrator.fileDiff(project.daemonId, project.id, location.id, file.from ? { path: file.path, from: file.from } : { path: file.path }, options).then((diff) => ({ diff }))
          : orchestrator.prFileDiff(project.daemonId, project.id, location.id, pr, file.path, options);
      answer.then(
        (value) => {
          if (diffToken.current === mine) setDiff({ kind: "ready", ...value });
        },
        (err: unknown) => {
          if (diffToken.current === mine) setDiff({ kind: "failed", reason: changesErrorKey(err, pr !== undefined) });
        },
      );
    },
    [orchestrator, project.daemonId, project.id, location.id, pr],
  );

  const load = useCallback(() => {
    const mine = ++listToken.current;
    setRefreshing(true);
    const answer: Promise<Listing> = pr === undefined ? orchestrator.listChanges(project.daemonId, project.id, location.id) : orchestrator.listPrChanges(project.daemonId, project.id, pr);
    answer.then(
      (value) => {
        if (listToken.current !== mine) return;
        last.current = value;
        setRefreshing(false);
        setList({ kind: "ready", list: value, stale: false, pr });
        const first = opening.current ? value.files[0] : undefined;
        opening.current = false;
        const open = selectedRef.current;
        if (!open) {
          if (first) read(first, false);
          return;
        }
        const still = value.files.find((f) => f.path === open.path);
        if (still) {
          read(still, forced.current === still.path, true);
        } else {
          diffToken.current++;
          setSelected(undefined);
          setDiff({ kind: "idle" });
          setDropped(open.path);
        }
      },
      (err: unknown) => {
        if (listToken.current !== mine) return;
        setRefreshing(false);
        const offline = isOffline(err);
        const reason = changesErrorKey(err, pr !== undefined);
        if (!last.current) setList({ kind: "failed", reason, offline, pr });
        else if (offline) setList({ kind: "ready", list: last.current, stale: true, pr });
        else setList({ kind: "ready", list: last.current, stale: false, error: reason, pr });
      },
    );
  }, [orchestrator, project.daemonId, project.id, location.id, pr, read]);

  useEffect(() => {
    last.current = undefined;
    opening.current = true;
    selectedRef.current = undefined;
    forced.current = undefined;
    setList({ kind: "loading" });
    setSelected(undefined);
    setDiff({ kind: "idle" });
    setDropped(undefined);
    load();
    return () => {
      listToken.current++;
      diffToken.current++;
    };
  }, [load]);

  const select = useCallback(
    (file: ChangedFile) => {
      setDropped(undefined);
      forced.current = undefined;
      read(file, false);
    },
    [read],
  );
  const showAnyway = useCallback(() => {
    if (!selected) return;
    forced.current = selected.path;
    read(selected, true);
  }, [read, selected]);
  const refresh = useCallback(() => {
    setDropped(undefined);
    load();
  }, [load]);
  return { list, selected, diff, dropped, refreshing, select, showAnyway, refresh };
}
