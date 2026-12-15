// Whether the signed-in caller may change anything (#1736 R5): the one predicate every changing
// control asks. It follows the role the server sends, so a role change shows or hides controls in
// place; until the role is known it is false (FR-002).
import { useSyncExternalStore } from "react";
import { mayChange } from "@micold/protocol";
import { useApi } from "./ApiProvider";

export function useMayChange(): boolean {
  const { caller } = useApi().orchestrator;
  return mayChange(useSyncExternalStore(caller.subscribe, caller.get, caller.get));
}
