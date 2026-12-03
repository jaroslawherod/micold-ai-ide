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
  const params = useGlobalSearchParams<Record<string, string | string[]>>();
  const raw = Array.isArray(params.session) ? params.session[0] : params.session;
  const open = raw ? toSessionId(raw) : undefined;
  // URL changes this hook asked for, oldest first, not yet seen: each is by hand. Any other change
  // (Back, Forward, a loaded URL) is history.
  const asked = useRef<(SessionId | undefined)[]>([]);
  const seen = useRef<{ open: SessionId | undefined; fromHistory: boolean } | null>(null);
  const others = useRef(params);
  others.current = params;
  const [, rerender] = useReducer((n: number) => n + 1, 0);
  const pending = asked.current;
  // Settled: the URL is where the last request sent it, even if it came back to where it was.
  const settled = pending.length > 0 && pending[pending.length - 1] === open;
  if (!seen.current || seen.current.open !== open || settled) {
    const at = pending.lastIndexOf(open);
    seen.current = { open, fromHistory: at < 0 };
    asked.current = at < 0 ? [] : pending.slice(at + 1);
  }
  const navigate = useCallback(
    (id: SessionId | undefined, how: "push" | "replace") => {
      const pending = asked.current;
      // Asked for already (a double click, a key held down): one entry, not two.
      if (pending.length > 0 ? pending[pending.length - 1] === id : seen.current?.open === id) {
        // Opened again by hand: it takes the keyboard now.
        if (pending.length === 0 && seen.current?.fromHistory) {
          seen.current = { open: id, fromHistory: false };
          rerender();
        }
        return;
      }
      pending.push(id);
      // The page's other query parameters stay.
      const rest = { ...others.current };
      delete rest.session;
      router[how]({ pathname: "/", params: id ? { ...rest, session: id } : rest } as never);
    },
    [router],
  );
  const go = useCallback((id: SessionId | undefined) => navigate(id, "push"), [navigate]);
  const replace = useCallback((id: SessionId | undefined) => navigate(id, "replace"), [navigate]);
  return { open, fromHistory: seen.current?.fromHistory ?? true, go, replace };
}
