// Holds this tab's session store. It looks for a session in the refresh cookie once (a reload), and
// clears the store when the auth service reports the session lost (expiry mid-use); the guard then
// sends the person to sign-in with the open route as `returnTo`.
import React, { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { useStore } from "zustand";
import type { AuthService, AuthSession } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { resetDrafts } from "../../platform/drafts";
import { resetSidebarState } from "../platform/sidebar/sidebarState";
import { createSessionStore, type SessionState, type SessionStore } from "./sessionStore";

/** One restore per auth service: a refresh token is single use, so a second look (React's dev double effect) would read as a replay. */
const restores = new WeakMap<object, Promise<AuthSession | null>>();
function restoreOnce(auth: AuthService): Promise<AuthSession | null> {
  let restore = restores.get(auth);
  if (!restore) {
    restore = auth.restoreSession!().catch(() => null);
    restores.set(auth, restore);
  }
  return restore;
}

const SessionContext = createContext<SessionStore | undefined>(undefined);

export function SessionProvider({ children }: { children: ReactNode }) {
  const { auth } = useApi();
  const [store] = useState(() => createSessionStore(auth.restoreSession !== undefined));
  useEffect(() => auth.onSessionLost(() => {
      store.getState().lose();
      resetSidebarState();
      resetDrafts();
    }), [auth, store]);
  useEffect(() => {
    if (!auth.restoreSession) return;
    let live = true;
    void restoreOnce(auth).then((session) => {
      if (!live) return;
      if (session) store.getState().setSession(session);
      store.getState().finishRestoring();
    });
    return () => {
      live = false;
    };
  }, [auth, store]);
  return <SessionContext.Provider value={store}>{children}</SessionContext.Provider>;
}

export function useSession<T>(select: (s: SessionState) => T): T {
  const store = useContext(SessionContext);
  if (!store) throw new Error("useSession needs a SessionProvider above it");
  return useStore(store, select);
}
