// Back/Forward over opened sessions (#2061 T087, FR-040): opening a session or the Overview pushes a
// browser history entry `?session=<id>`, and the browser's Back/Forward reopen it. A session reached
// that way is marked `fromHistory`, so the content pane leaves keyboard focus with the app (T088).
import { useCallback, useEffect, useRef, useState } from "react";
import { Platform } from "react-native";
import { sessionId as toSessionId, type SessionId } from "@micold/protocol";

const PARAM = "session";

/** The session a URL's query names, if any. */
export function sessionFromSearch(search: string): SessionId | undefined {
  const id = new URLSearchParams(search).get(PARAM);
  return id ? toSessionId(id) : undefined;
}

/** `search` with the session parameter set to `id`, or removed for the Overview; other parameters kept. */
export function searchWith(search: string, id: SessionId | undefined): string {
  const params = new URLSearchParams(search);
  if (id) params.set(PARAM, id);
  else params.delete(PARAM);
  const s = params.toString();
  return s ? `?${s}` : "";
}

export interface SessionHistory {
  open: SessionId | undefined;
  /** True when `open` was reached by Back/Forward (or the page's URL), not by a click or a key. */
  fromHistory: boolean;
  go(id: SessionId | undefined): void;
}

const hasHistory = () => Platform.OS === "web" && typeof window !== "undefined" && typeof window.history?.pushState === "function";

export function useSessionHistory(): SessionHistory {
  const [state, setState] = useState<{ open: SessionId | undefined; fromHistory: boolean }>(() => ({
    open: hasHistory() ? sessionFromSearch(window.location.search) : undefined,
    fromHistory: true,
  }));
  useEffect(() => {
    if (!hasHistory()) return;
    const listener = () => setState({ open: sessionFromSearch(window.location.search), fromHistory: true });
    window.addEventListener("popstate", listener);
    return () => window.removeEventListener("popstate", listener);
  }, []);
  const current = useRef(state.open);
  current.current = state.open;
  const go = useCallback((id: SessionId | undefined) => {
    if (current.current !== id && hasHistory()) {
      const { pathname, search, hash } = window.location;
      window.history.pushState(window.history.state, "", `${pathname}${searchWith(search, id)}${hash}`);
    }
    current.current = id;
    setState({ open: id, fromHistory: false });
  }, []);
  return { ...state, go };
}
