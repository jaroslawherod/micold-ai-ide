// One setup follow per location, shared by everything that shows it (#2061 M6a2b): the sidebar's row
// tag and the Setup dialog read the same follow, since the orchestrator keeps one follow per location
// per socket. The follow opens with its first reader, opens again when the connection returns after a
// drop or a refusal, and closes with its last reader.
import type { LocationRef, OrchestratorApi } from "@micold/protocol";
import { initialSetup, onSetupEvent, type SetupView } from "./run";

type Reader = (view: SetupView) => void;

interface Follow {
  view: SetupView;
  readers: Set<Reader>;
  stop: () => void;
}

const follows = new WeakMap<OrchestratorApi, Map<string, Follow>>();

function start(orchestrator: OrchestratorApi, where: LocationRef, follow: Follow): () => void {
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
  open();
  const offConnection = orchestrator.connection.subscribe((c) => {
    const view = follow.view;
    if (c.kind !== "connected" || (view.connection !== "disconnected" && view.connection !== "refused")) return;
    apply({ ...view, connection: "opening", refused: null });
    open();
  });
  return () => {
    offConnection();
    off?.();
    handle?.close();
    handle = null;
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
    follow.readers.add(read);
    read(follow.view);
  } else {
    follow = { view: initialSetup(), readers: new Set([read]), stop: () => {} };
    byLocation.set(key, follow);
    read(follow.view);
    follow.stop = start(orchestrator, { daemon: where.daemon, project: where.project, location: where.location }, follow);
  }
  const held = follow;
  const locations = byLocation;
  return () => {
    if (!held.readers.delete(read) || held.readers.size > 0) return;
    if (locations.get(key) === held) locations.delete(key);
    held.stop();
  };
}
