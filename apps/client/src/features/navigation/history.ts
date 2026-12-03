// Back/Forward over opened sessions (#2061 T087, FR-040): opening a session or the Overview pushes a
// browser history entry `?session=<id>` through expo-router, so its own history stays in step, and
// the browser's Back/Forward reopen it. A session reached that way is marked `fromHistory`, so the
// content pane leaves keyboard focus with the app (T088).
import { useCallback, useEffect, useReducer, useRef } from "react";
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
  const params = useGlobalSearchParams<Record<string, string | string[]>>();
  const raw = Array.isArray(params.session) ? params.session[0] : params.session;
  const open = raw ? toSessionId(raw) : undefined;
  // The browser's Back/Forward fire `popstate`; a URL change after one is history, any other is ours.
  const popped = useRef(true);
  // The last session asked for and not reached yet: a second request for it adds no entry.
  const asked = useRef<{ id: SessionId | undefined } | null>(null);
  useEffect(() => {
    if (typeof window === "undefined" || typeof window.addEventListener !== "function") return;
    const listener = () => {
      popped.current = true;
      asked.current = null;
    };
    window.addEventListener("popstate", listener);
    return () => window.removeEventListener("popstate", listener);
  }, []);
  const seen = useRef<{ open: SessionId | undefined; fromHistory: boolean } | null>(null);
  if (!seen.current || seen.current.open !== open) {
    seen.current = { open, fromHistory: popped.current };
    popped.current = false;
    asked.current = null;
  } else if (asked.current?.id === open) asked.current = null;
  const others = useRef(params);
  others.current = params;
  const [, rerender] = useReducer((n: number) => n + 1, 0);
  const navigate = useCallback(
    (id: SessionId | undefined, how: "push" | "replace") => {
      if (asked.current && asked.current.id === id) return;
      if (!asked.current && seen.current?.open === id) {
        // Opened again by hand: it takes the keyboard now.
        if (seen.current?.fromHistory) {
          seen.current = { open: id, fromHistory: false };
          rerender();
        }
        return;
      }
      asked.current = { id };
      popped.current = false;
      // The page's other query parameters stay (one value each).
      const rest: Record<string, string> = {};
      for (const [k, v] of Object.entries(others.current)) {
        const one = Array.isArray(v) ? v[0] : v;
        if (k !== "session" && typeof one === "string") rest[k] = one;
      }
      router[how]({ pathname: "/", params: id ? { ...rest, session: id } : rest } as never);
    },
    [router],
  );
  const go = useCallback((id: SessionId | undefined) => navigate(id, "push"), [navigate]);
  const replace = useCallback((id: SessionId | undefined) => navigate(id, "replace"), [navigate]);
  return { open, fromHistory: seen.current.fromHistory, go, replace };
}
