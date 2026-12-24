// Whether the signed-in caller may change anything (#1736 R5): the one predicate every changing
// control asks. It follows the role the server sends, so a role change shows or hides controls in
// place; until the role is known it is false (FR-002).
import { useEffect, useState, useSyncExternalStore, type Dispatch, type SetStateAction } from "react";
import { callerRoleOf, mayChange, type CallerRole } from "@micold/protocol";
import { useApi } from "./ApiProvider";

export function useMayChange(): boolean {
  const { caller } = useApi().orchestrator;
  return mayChange(useSyncExternalStore(caller.subscribe, caller.get, caller.get));
}

/** The role the caller holds as the client knows it: `unknown` until the server says. */
export function useCallerRole(): CallerRole {
  const { caller } = useApi().orchestrator;
  return callerRoleOf(useSyncExternalStore(caller.subscribe, caller.get, caller.get));
}

/**
 * State for something that changes things (a dialog, a pending action): it reads as `idle` while the
 * caller may not change anything, and goes back to `idle` for good when the role drops, so a
 * demotion closes it and a later raise does not bring it back (#1736 FR-004, FR-005).
 */
export function useChangingState<T>(idle: T): [T, Dispatch<SetStateAction<T>>] {
  const may = useMayChange();
  const [value, set] = useState<T>(idle);
  useEffect(() => {
    if (!may) set(idle);
  }, [may, idle]);
  return [may ? value : idle, set];
}
