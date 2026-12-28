// The owner's user list (#1953 FR-001): read when its section is shown and again on `reload`, the list staying
// on screen meanwhile (#3109 FR-007). `forbidden` marks a user who is not an owner, and an orchestrator that
// predates the read (`unknown_type`) counts as not offering it; neither shows the users screen.
import { useCallback } from "react";
import type { UserSummary } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { errorMessageId } from "../../platform/api/errors";
import { useRead, type Read } from "../../platform/api/useRead";

export type UsersState =
  | { status: "forbidden" }
  | { status: "unavailable" }
  | { status: "offered"; read: Read<UserSummary[]> };

export function useUsers(): UsersState {
  const { orchestrator } = useApi();
  const read = useRead(useCallback(() => orchestrator.listUsers(), [orchestrator]));
  const { failure } = read;
  if (failure === errorMessageId("forbidden")) return { status: "forbidden" };
  if (failure === errorMessageId("unknown_type")) return { status: "unavailable" };
  return { status: "offered", read };
}
