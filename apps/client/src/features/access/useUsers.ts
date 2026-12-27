// The owner's user list (#1953 FR-001): read on mount and again on `reload`. `forbidden` marks a
// user who is not an owner, and an orchestrator that predates the read (`unknown_type`) counts as
// not offering it; neither shows the users screen.
import { useCallback, useEffect, useState } from "react";
import { ApiError, type UserSummary } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";

export type UsersState =
  | { status: "loading" }
  | { status: "forbidden" }
  | { status: "unavailable" }
  | { status: "failed"; reason: MessageId }
  | { status: "ready"; users: UserSummary[]; reload(): void };

export function useUsers(): UsersState {
  const { orchestrator } = useApi();
  const [state, setState] = useState<UsersState>({ status: "loading" });
  const [round, setRound] = useState(0);
  const reload = useCallback(() => setRound((n) => n + 1), []);
  useEffect(() => {
    let current = true;
    orchestrator.listUsers().then(
      (users) => current && setState({ status: "ready", users, reload }),
      (err: unknown) => {
        if (!current) return;
        if (err instanceof ApiError && err.code === "forbidden") setState({ status: "forbidden" });
        else if (err instanceof ApiError && err.code === "unknown_type") setState({ status: "unavailable" });
        else setState({ status: "failed", reason: errorKeyOf(err) });
      },
    );
    return () => {
      current = false;
    };
  }, [orchestrator, reload, round]);
  return state;
}
