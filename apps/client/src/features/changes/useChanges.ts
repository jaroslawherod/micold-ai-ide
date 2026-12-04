// A location's change list and the selected file's diff (#2098, FR-007, FR-008). Each read carries a
// token: an answer for a location or file the user has since left, or for a read a Refresh replaced,
// is dropped. Refresh re-reads the list (header included) and the open diff; an offline daemon
// (code `daemon_unreachable`, as `features/session/errors.ts` keys it) keeps the last list, marked stale.
import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError, type ChangedFile, type ChangeList, type FileDiff, type Location, type Project } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";

export type ListState =
  | { kind: "loading" }
  | { kind: "failed"; reason: MessageId; offline: boolean }
  /** `stale`: the last list read, kept while the daemon is offline. `error`: a Refresh failed for
   *  another reason (a timeout, say); the last list stays beside its message. */
  | { kind: "ready"; list: ChangeList; stale: boolean; error?: MessageId };
export type DiffState = { kind: "idle" } | { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; diff: FileDiff };

export interface Changes {
  list: ListState;
  selected?: ChangedFile;
  diff: DiffState;
  /** Set when a Refresh deselected a file that no longer changed: its path. */
  dropped?: string;
  refreshing: boolean;
  /** Counts Refreshes: the header's PR and CI badge re-reads when it changes. */
  generation: number;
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
const CODES: Readonly<Record<string, MessageId>> = {
  not_found: "changes.reason.notFound",
  timeout: "changes.reason.timeout",
  daemon_unreachable: "changes.reason.offline",
};

/** The Changes view's message for whatever a change read threw. */
export function changesErrorKey(err: unknown): MessageId {
  if (err instanceof ApiError) {
    if (err.code === "refused" && err.reason !== undefined && Object.hasOwn(REASONS, err.reason)) return REASONS[err.reason]!;
    if (Object.hasOwn(CODES, err.code)) return CODES[err.code]!;
  }
  return errorKeyOf(err);
}

const isOffline = (err: unknown) => err instanceof ApiError && err.code === "daemon_unreachable";

export function useChanges(project: Project, location: Location): Changes {
  const { orchestrator } = useApi();
  const [list, setList] = useState<ListState>({ kind: "loading" });
  const [selected, setSelected] = useState<ChangedFile | undefined>(undefined);
  const [diff, setDiff] = useState<DiffState>({ kind: "idle" });
  const [dropped, setDropped] = useState<string | undefined>(undefined);
  const [refreshing, setRefreshing] = useState(false);
  const [generation, setGeneration] = useState(0);
  // The open file the user asked to see over the size limits: a Refresh asks for it the same way.
  const forced = useRef<string | undefined>(undefined);
  const listToken = useRef(0);
  const diffToken = useRef(0);
  const last = useRef<ChangeList | undefined>(undefined);
  const selectedRef = useRef<ChangedFile | undefined>(undefined);
  selectedRef.current = selected;

  const read = useCallback(
    (file: ChangedFile, forceLarge: boolean) => {
      const mine = ++diffToken.current;
      // Re-reading the open file (a Refresh) keeps its diff on screen until the answer, so a review
      // comment being written under one of its lines is not thrown away (#2061 M5f1).
      const same = selectedRef.current?.path === file.path;
      setSelected(file);
      setDiff((was) => (same && was.kind === "ready" ? was : { kind: "loading" }));
      orchestrator.fileDiff(project.daemonId, project.id, location.id, file.from ? { path: file.path, from: file.from } : { path: file.path }, forceLarge ? { forceLarge } : undefined).then(
        (value) => {
          if (diffToken.current === mine) setDiff({ kind: "ready", diff: value });
        },
        (err: unknown) => {
          if (diffToken.current === mine) setDiff({ kind: "failed", reason: changesErrorKey(err) });
        },
      );
    },
    [orchestrator, project.daemonId, project.id, location.id],
  );

  const load = useCallback(() => {
    const mine = ++listToken.current;
    setRefreshing(true);
    orchestrator.listChanges(project.daemonId, project.id, location.id).then(
      (value) => {
        if (listToken.current !== mine) return;
        last.current = value;
        setRefreshing(false);
        setList({ kind: "ready", list: value, stale: false });
        const open = selectedRef.current;
        if (!open) return;
        const still = value.files.find((f) => f.path === open.path);
        if (still) {
          read(still, forced.current === still.path);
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
        if (!last.current) setList({ kind: "failed", reason: changesErrorKey(err), offline });
        else if (offline) setList({ kind: "ready", list: last.current, stale: true });
        else setList({ kind: "ready", list: last.current, stale: false, error: changesErrorKey(err) });
      },
    );
  }, [orchestrator, project.daemonId, project.id, location.id, read]);

  useEffect(() => {
    last.current = undefined;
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
    setGeneration((g) => g + 1);
    load();
  }, [load]);
  return { list, selected, diff, dropped, refreshing, generation, select, showAnyway, refresh };
}
