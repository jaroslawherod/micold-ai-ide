// A location's change list and the selected file's diff (#2098, FR-007). Each read carries a token:
// an answer for a location or file the user has since left is dropped.
import { useCallback, useEffect, useRef, useState } from "react";
import type { ChangedFile, ChangeList, FileDiff, Location, Project } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";

export type ListState = { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; list: ChangeList };
export type DiffState = { kind: "idle" } | { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; diff: FileDiff };

export interface Changes {
  list: ListState;
  selected?: ChangedFile;
  diff: DiffState;
  select: (file: ChangedFile) => void;
  /** Asks again for the selected file's diff, over the size limits. */
  showAnyway: () => void;
}

export function useChanges(project: Project, location: Location): Changes {
  const { orchestrator } = useApi();
  const [list, setList] = useState<ListState>({ kind: "loading" });
  const [selected, setSelected] = useState<ChangedFile | undefined>(undefined);
  const [diff, setDiff] = useState<DiffState>({ kind: "idle" });
  const token = useRef(0);
  useEffect(() => {
    const mine = ++token.current;
    setList({ kind: "loading" });
    setSelected(undefined);
    setDiff({ kind: "idle" });
    orchestrator.listChanges(project.daemonId, project.id, location.id).then(
      (value) => {
        if (token.current === mine) setList({ kind: "ready", list: value });
      },
      (err: unknown) => {
        if (token.current === mine) setList({ kind: "failed", reason: errorKeyOf(err) });
      },
    );
    return () => {
      token.current++;
    };
  }, [orchestrator, project.daemonId, project.id, location.id]);
  const read = useCallback(
    (file: ChangedFile, forceLarge: boolean) => {
      const mine = ++token.current;
      setSelected(file);
      setDiff({ kind: "loading" });
      orchestrator.fileDiff(project.daemonId, project.id, location.id, file.from ? { path: file.path, from: file.from } : { path: file.path }, forceLarge ? { forceLarge } : undefined).then(
        (value) => {
          if (token.current === mine) setDiff({ kind: "ready", diff: value });
        },
        (err: unknown) => {
          if (token.current === mine) setDiff({ kind: "failed", reason: errorKeyOf(err) });
        },
      );
    },
    [orchestrator, project.daemonId, project.id, location.id],
  );
  const select = useCallback((file: ChangedFile) => read(file, false), [read]);
  const showAnyway = useCallback(() => {
    if (selected) read(selected, true);
  }, [read, selected]);
  return { list, selected, diff, select, showAnyway };
}
