// The app's main address (#2989 FR-001, FR-014): the coordinator desk. An address saved before "All sessions"
// had its own names a session, a worktree's Changes or Runs, or a file: it is replaced by `/sessions` with the same query.
import React, { useEffect } from "react";
import { useGlobalSearchParams, useRouter } from "expo-router";
import { DeskRoute } from "../../src/features/coordination/desk/DeskRoute";

export default function Index() {
  const router = useRouter();
  const params = useGlobalSearchParams<Record<string, string | string[]>>();
  const moved = ["session", "changes", "runs", "file"].some((k) => params[k]);
  useEffect(() => {
    if (moved) router.replace({ pathname: "/sessions", params } as never);
    // The address it was opened with, once.
  }, []);
  return moved ? null : <DeskRoute />;
}
