// Whether the cluster has room for the larger size that an open proposal asks for (#3079 FR-018 to FR-022).
// Asked when the card shows and every 60 s while it does; it reserves nothing and holds no answer back. A
// proposal that asks for nothing larger is refused by the orchestrator, and then nothing is said.
import React, { useCallback, useEffect } from "react";
import { ApiError, type RoomAnswer, type WorkerProposal } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useLazyRead } from "../../platform/api/useRead";
import { useShown } from "../../platform/shown";
import { useNow } from "../../platform/useNow";
import { useT } from "../../i18n/IntlProvider";
import { AppBanner } from "../../ui";
import { ReadNote } from "../../ui/ReadNote";
import { Mark } from "./Mark";

/** How old an answer may get while it is looked at (FR-020). */
const ASK_EVERY_MS = 60_000;
/** The settings whose larger value needs room. */
const SIZES: readonly WorkerProposal["setting"][] = ["memory", "memory_request", "cpu"];
/** Refusals that mean there is nothing to say. */
const SILENT: readonly string[] = ["not_a_larger_size", "not_open"];

export function ProposalRoom({ proposal }: { proposal: WorkerProposal }) {
  return proposal.state === "open" && SIZES.includes(proposal.setting) ? <Asked id={proposal.id} /> : null;
}

function Asked({ id }: { id: string }) {
  const t = useT();
  const { orchestrator } = useApi();
  const shown = useShown();
  const read = useLazyRead(
    useCallback(
      (): Promise<RoomAnswer | "silent"> =>
        orchestrator.proposalRoom(id).then(
          ({ answer }) => answer,
          (err: unknown) => {
            if (err instanceof ApiError && SILENT.includes(err.reason ?? "")) return "silent";
            throw err;
          },
        ),
      [orchestrator, id],
    ),
  );
  const { value, reload } = read;
  // The one thing here that no event tells of: the room in a cluster changes by itself.
  const tick = useNow(ASK_EVERY_MS);
  useEffect(() => {
    if (shown) reload();
  }, [shown, reload, tick]);
  if (value === "silent") return null;
  const testID = `proposal-room-${id}`;
  return (
    <>
      <ReadNote read={read} name={t("proposal.room.name")} testID={testID} onRetry={reload} />
      {value === "no_room" ? <AppBanner tone="warning" testID={testID} text={t("proposal.room.noRoom")} /> : null}
      {value === "room" ? <Mark testID={testID} icon="check-circle-outline" text={t("proposal.room.room")} /> : null}
      {value === "unknown" ? <Mark testID={testID} icon="help-circle-outline" text={t("proposal.room.unknown")} /> : null}
    </>
  );
}
