// One setup follow per location, shared by everything that shows it (#2061 M6a2b): the sidebar's row
// tag and the Setup dialog read the same follow, since the orchestrator keeps one follow per location
// per socket. The follow opens with its first reader, opens again after a drop or a refusal when the
// connection returns or another reader joins, and closes with its last reader.
import type { ApiErrorCode, LocationRef, OrchestratorApi } from "@micold/protocol";
import { initialSetup, onSetupEvent, type SetupView } from "./run";

type Reader = (view: SetupView) => void;

interface Follow {
  view: SetupView;
  readers: Set<Reader>;
  stop: () => void;
  /** Opens the follow again: `joined` when a reader joins, else as when the connection returns. */
  retry: (joined: boolean) => void;
}

/** Refusals a joining reader tries again; the others (an unknown location, no permission) stand until the connection returns. */
const PASSING: ReadonlySet<ApiErrorCode> = new Set<ApiErrorCode>(["timeout", "unavailable", "internal"]);

const follows = new WeakMap<OrchestratorApi, Map<string, Follow>>();

function start(orchestrator: OrchestratorApi, where: LocationRef, follow: Follow): Pick<Follow, "stop" | "retry"> {
  let handle: ReturnType<OrchestratorApi["openSetup"]> | null = null;
  let off: (() => void) | null = null;
  const apply = (next: SetupView) => {
    follow.view = next;
    for (const read of [...follow.readers]) read(next);
  };
  const open = () => {
    off?.();
    handle?.close();
    const h = orchestrator.openSetup(where);
    handle = h;
    off = h.onEvent((event) => {
      if (handle !== h) return;
      apply(onSetupEvent(follow.view, event));
      // The daemon's relay ended while the socket stayed up (no connection change follows).
      if (event.type === "disconnected" && orchestrator.connection.get().kind === "connected")
        queueMicrotask(() => {
          if (handle === h) open();
        });
    });
  };
  // A follow refused or lost while connected opens again when the connection returns, or when a reader
  // joins after a loss or a passing refusal.
  const retry = (joined: boolean) => {
    const view = follow.view;
    if (orchestrator.connection.get().kind !== "connected" || (view.connection !== "disconnected" && view.connection !== "refused")) return;
    if (joined && view.connection === "refused" && !(view.refused && PASSING.has(view.refused.code))) return;
    apply({ ...view, connection: "opening", refused: null });
    open();
  };
  open();
  const offConnection = orchestrator.connection.subscribe((c) => {
    if (c.kind === "connected") retry(false);
  });
  return {
    retry,
    stop: () => {
      offConnection();
      off?.();
      handle?.close();
      handle = null;
    },
  };
}

/** Reads `where`'s setup run: `read` gets the view now and on every change, until the returned call. */
export function followSetup(orchestrator: OrchestratorApi, where: LocationRef, read: Reader): () => void {
  let byLocation = follows.get(orchestrator);
  if (!byLocation) {
    byLocation = new Map();
    follows.set(orchestrator, byLocation);
  }
  const key = `${where.daemon}\n${where.project}\n${where.location}`;
  let follow = byLocation.get(key);
  if (follow) {
    follow.retry(true);
    follow.readers.add(read);
    read(follow.view);
  } else {
    follow = { view: initialSetup(), readers: new Set([read]), stop: () => {}, retry: () => {} };
    byLocation.set(key, follow);
    read(follow.view);
    Object.assign(follow, start(orchestrator, { daemon: where.daemon, project: where.project, location: where.location }, follow));
  }
  const held = follow;
  const locations = byLocation;
  return () => {
    if (!held.readers.delete(read) || held.readers.size > 0) return;
    if (locations.get(key) === held) locations.delete(key);
    held.stop();
  };
}
