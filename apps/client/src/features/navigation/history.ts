// Back/Forward over opened sessions (#2061 T087, FR-040): opening a session or the Overview pushes a
// browser history entry `?session=<id>` through expo-router, so its own history stays in step, and
// the browser's Back/Forward reopen it. A session reached that way is marked `fromHistory`, so the
// content pane leaves keyboard focus with the app (T088).
import { useCallback, useReducer, useRef } from "react";
import { useGlobalSearchParams, useRouter } from "expo-router";
import { sessionId as toSessionId, type SessionId } from "@micold/protocol";

export interface SessionHistory {
  open: SessionId | undefined;
  /** True when `open` was reached by Back/Forward (or the page's URL), not by a click or a key. */
  fromHistory: boolean;
  go(id: SessionId | undefined): void;
  /** Like `go`, but replaces the current entry: for a session that ended, so Back skips it. */
  replace(id: SessionId | undefined): void;
}

export function useSessionHistory(): SessionHistory {
  const router = useRouter();
  const { session } = useGlobalSearchParams<{ session?: string | string[] }>();
  const raw = Array.isArray(session) ? session[0] : session;
  const open = raw ? toSessionId(raw) : undefined;
  // A URL change this hook asked for is by hand; any other (Back, Forward, a loaded URL) is history.
  const asked = useRef<{ id: SessionId | undefined } | null>(null);
  const seen = useRef<{ open: SessionId | undefined; fromHistory: boolean } | null>(null);
  const [, rerender] = useReducer((n: number) => n + 1, 0);
  if (!seen.current || seen.current.open !== open) {
    seen.current = { open, fromHistory: !(asked.current && asked.current.id === open) };
    asked.current = null;
  }
  const navigate = useCallback(
    (id: SessionId | undefined, how: "push" | "replace") => {
      if (seen.current?.open === id) {
        // Opened again by hand: it takes the keyboard now.
        if (seen.current?.fromHistory) {
          seen.current = { open: id, fromHistory: false };
          rerender();
        }
        return;
      }
      asked.current = { id };
      router[how]({ pathname: "/", params: id ? { session: id } : {} } as never);
    },
    [router],
  );
  const go = useCallback((id: SessionId | undefined) => navigate(id, "push"), [navigate]);
  const replace = useCallback((id: SessionId | undefined) => navigate(id, "replace"), [navigate]);
  return { open, fromHistory: seen.current?.fromHistory ?? true, go, replace };
}
