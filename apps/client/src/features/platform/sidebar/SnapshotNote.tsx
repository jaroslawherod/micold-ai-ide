// What stands where something of the snapshot will be before the first one came (#3109 FR-008): the indicator,
// or why it could not be loaded. Once the app has stopped trying to connect, its connection banner speaks.
// Opening its tab again does not ask for a snapshot, so the reason has a retry, except offline, where a
// read cannot be sent: the connection banner reconnects.
import React from "react";
import { ReadNote, type ReadNoteProps } from "../../../ui";
import { useSnapshot } from "./SnapshotProvider";

export function SnapshotNote(props: Omit<ReadNoteProps, "read" | "onRetry">) {
  const loaded = useSnapshot((s) => s.snapshot !== null);
  const failure = useSnapshot((s) => s.failure);
  const loading = useSnapshot((s) => s.loading);
  const reload = useSnapshot((s) => s.reload);
  const offline = useSnapshot((s) => s.connection.kind === "offline");
  if (loaded || (offline && !failure)) return null;
  return <ReadNote {...props} read={{ value: undefined, failure, loading: loading && !offline }} onRetry={offline ? undefined : reload} />;
}
