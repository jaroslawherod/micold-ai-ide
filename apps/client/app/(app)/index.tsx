// The app's main address (#2989 FR-001, FR-014). An address saved before "All sessions" had its own
// names a session, a worktree's Changes or Runs, or a file: it is replaced by `/sessions` with the same query.
import { useEffect } from "react";
import { useGlobalSearchParams, useRouter } from "expo-router";

export default function Index() {
  const router = useRouter();
  const params = useGlobalSearchParams<Record<string, string | string[]>>();
  useEffect(() => {
    router.replace({ pathname: "/sessions", params } as never);
    // The address it was opened with, once.
  }, []);
  return null;
}
