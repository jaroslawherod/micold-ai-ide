// The signed-in session, in memory only (FR-006): a zustand store with no persistence, so a reload
// signs the person out and nothing token-shaped reaches web storage or a cookie (a reload gets a new
// token from the refresh cookie instead, `restoring` below). Each tab is its own JS realm and so its
// own store; `createSessionStore` makes a fresh one per app (and per test).
import { createStore, type StoreApi } from "zustand/vanilla";
import type { AuthSession } from "@micold/protocol";

export interface SessionState {
  session: AuthSession | null;
  /** Whether a session is being looked for in the refresh cookie: the route waits for the answer (#1733 M3). */
  restoring: boolean;
  /** Why the person is at sign-in again, when a session ended under them. */
  notice: "expired" | null;
  setSession(session: AuthSession): void;
  /** The session ended mid-use. */
  lose(): void;
  clear(): void;
  finishRestoring(): void;
}

export type SessionStore = StoreApi<SessionState>;

/** `restoring` starts true when the auth service can restore a session. */
export function createSessionStore(restoring = false): SessionStore {
  return createStore<SessionState>()((set) => ({
    session: null,
    restoring,
    notice: null,
    setSession: (session) => set({ session, notice: null }),
    lose: () => set({ session: null, notice: "expired" }),
    clear: () => set({ session: null }),
    finishRestoring: () => set({ restoring: false }),
  }));
}
