// Sign out (2174 FR-007, US5 scenario 2): end the session with the auth service, forget it in this
// tab, and land on the sign-in page. The local session goes even when the service call fails.
import { useCallback } from "react";
import { useRouter } from "expo-router";
import { useApi } from "../../platform/api/ApiProvider";
import { useSession } from "./SessionProvider";
import { resetDrafts } from "../../platform/drafts";
import { resetKeptTerminals } from "../sessions/keptTerminals";
import { resetSidebarState } from "../platform/sidebar/sidebarState";

export function useSignOut(): () => Promise<void> {
  const { auth } = useApi();
  const clear = useSession((s) => s.clear);
  const router = useRouter();
  return useCallback(async () => {
    try {
      await auth.signOut();
    } catch {
      // signed out here all the same
    } finally {
      clear();
      resetSidebarState();
      resetKeptTerminals();
      resetDrafts();
      router.replace("/sign-in" as never);
    }
  }, [auth, clear, router]);
}
