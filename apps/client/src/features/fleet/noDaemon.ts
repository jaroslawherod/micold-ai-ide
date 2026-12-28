// What the client says while no daemon is online (#3074 FR-015, contracts/ui.md): one is waited for, its start
// failed, or none is connected. It follows the snapshot; whether provisioning is offered is asked once while no
// daemon is online, for every place that shows it, and only while one of them is on screen (#3109).
import { useEffect, useRef } from "react";
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import { ApiError, type OrchestratorApi, type ProvisionedSummary, type Snapshot } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useApi } from "../../platform/api/ApiProvider";
import { useShown } from "../../platform/shown";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

export type NoDaemon = { state: "waiting" } | { state: "failed"; cause: string } | { state: "none" };

/** The state in a few words, for the places that have room for no more. */
export const NO_DAEMON_TITLE: Record<NoDaemon["state"], MessageId> = {
  waiting: "noDaemon.waiting.title",
  failed: "noDaemon.failed.title",
  none: "noDaemon.none.title",
};

/** The ids of the daemons the orchestrator makes; any other listed one is run by its operator. */
const PROVISIONED_ID = /^prov-/;
/** A row that comes up by itself or did: its daemon is waited for. */
const isUp = (row: ProvisionedSummary) => row.state === "starting" || row.state === "running" || row.state === "version_mismatch";
/** A person stopped it, or tried to: it is not started again by itself. */
const isStopped = (row: ProvisionedSummary) => row.state === "stopped" || (row.state === "failed" && (row.failure?.cause === "cancelled" || row.failure?.cause === "stop_failed"));

/**
 * The daemons online that a person can work with: never a worker's, which takes no new sessions, and a
 * coordinator's only while a project of the person is on it (its state area is not one).
 */
export function onlineDaemons({ daemons, provisioned = [], projects }: Pick<Snapshot, "daemons" | "provisioned" | "projects">): Snapshot["daemons"] {
  const used = new Set<string>(projects.filter((p) => !p.coordinator).map((p) => p.daemonId));
  const held = new Set<string>(provisioned.filter((row) => row.role === "worker" || (row.role && !used.has(row.id))).map((row) => row.id));
  return daemons.filter((d) => d.status === "online" && !held.has(d.id));
}

/** The state for `snapshot`; null while one of `onlineDaemons` is there, and while it is not known whether provisioning is `offered` and that decides. */
export function noDaemonOf(snapshot: Snapshot, offered: boolean | undefined): NoDaemon | null {
  if (onlineDaemons(snapshot).length > 0) return null;
  // The user's: not a coordinator's or a worker's, nor one that can never link again.
  const rows = (snapshot.provisioned ?? []).filter((row) => !row.role && !row.lost);
  const failed = rows.find((row) => row.failure && !isStopped(row) && !rows.some((other) => other !== row && isUp(other)));
  const made = rows.length === 0 && snapshot.daemons.every((d) => PROVISIONED_ID.test(d.id));
  if (offered === false || !(failed || made || rows.some(isUp))) return { state: "none" };
  if (offered === undefined) return null;
  return failed ? { state: "failed", cause: failed.failure!.reason } : { state: "waiting" };
}

/** How long after a read that failed the next one is made, in ms. */
const RETRY_MS = 5_000;

interface Offer {
  offered?: boolean;
  /**
   * Asks until it is answered, for as long as one place wants to know; returns the way to stop, which ends the
   * tries and lets a read under way land. A place that is `back` takes the answer there is.
   */
  ask(back: boolean): () => void;
}

const offers = new WeakMap<OrchestratorApi, StoreApi<Offer>>();

/** Whether provisioning is offered, one answer per orchestrator: the last one holds while it is asked again. */
function offerOf(orchestrator: OrchestratorApi): StoreApi<Offer> {
  const known = offers.get(orchestrator);
  if (known) return known;
  let asking = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let running = false;
  /** The last read was answered. */
  let answered = false;
  const store = createStore<Offer>()((set) => {
    const read = () => {
      running = true;
      answered = false;
      const land = (offered: boolean) => {
        running = false;
        answered = true;
        set({ offered });
      };
      orchestrator.listProvisioners().then(
        (kinds) => land(kinds.some((k) => k.offered)),
        (err: unknown) => {
          // An orchestrator that predates provisioning offers none.
          if (err instanceof ApiError && err.code === "unknown_type") return land(false);
          running = false;
          if (asking > 0) timer = setTimeout(read, RETRY_MS);
        },
      );
    };
    return {
      ask(back) {
        asking += 1;
        if (asking === 1 && !running && !(back && answered)) read();
        return () => {
          asking -= 1;
          if (asking === 0) clearTimeout(timer);
        };
      },
    };
  });
  offers.set(orchestrator, store);
  return store;
}

/** Why there is no daemon to work with now; null while one of `onlineDaemons` is there, before the first snapshot and while the connection is lost. */
export function useNoDaemon(): NoDaemon | null {
  const { orchestrator } = useApi();
  const snapshot = useSnapshot((s) => (s.connection.kind === "connected" ? s.snapshot : null));
  const offer = offerOf(orchestrator);
  const offered = useStore(offer, (s) => s.offered);
  const missing = snapshot !== null && onlineDaemons(snapshot).length === 0;
  const shown = useShown();
  // Whether this place asked since no daemon is online: hidden and shown again, it is back.
  const asked = useRef(false);
  useEffect(() => {
    if (!missing) asked.current = false;
    if (!missing || !shown) return undefined;
    const back = asked.current;
    asked.current = true;
    return offer.getState().ask(back);
  }, [missing, shown, offer]);
  return missing ? noDaemonOf(snapshot, offered) : null;
}

/** The state in a few words, for the reason of a control that needs a daemon; "waiting" until it is known. */
export function useNoDaemonTitle(): MessageId {
  return NO_DAEMON_TITLE[useNoDaemon()?.state ?? "waiting"];
}
