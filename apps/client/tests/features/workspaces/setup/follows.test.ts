// #2061 M6a2b: one setup follow per location, shared by its readers; a reader that joins a follow
// that was refused or lost while the socket stayed up opens it again (review A).
import type { LocationRef, OrchestratorApi, SetupEvent } from "@micold/protocol";
import { followSetup } from "../../../../src/features/workspaces/setup/follows";
import type { SetupView } from "../../../../src/features/workspaces/setup/run";

function fake() {
  const opened: { location: string; tell: (e: SetupEvent) => void; closed: boolean }[] = [];
  const orchestrator = {
    connection: { get: () => ({ kind: "connected" }), subscribe: () => () => {} },
    openSetup: (where: { location: string }) => {
      const listeners = new Set<(e: SetupEvent) => void>();
      const entry = { location: where.location, tell: (e: SetupEvent) => listeners.forEach((l) => l(e)), closed: false };
      opened.push(entry);
      return {
        close: () => {
          entry.closed = true;
        },
        onEvent: (cb: (e: SetupEvent) => void) => {
          listeners.add(cb);
          return () => listeners.delete(cb);
        },
      };
    },
  } as unknown as OrchestratorApi;
  return { orchestrator, opened };
}

const where = { daemon: "d1", project: "p", location: "p#a" } as LocationRef;

describe("followSetup", () => {
  it("opens one follow for several readers and closes it with the last", () => {
    const { orchestrator, opened } = fake();
    const a: SetupView[] = [];
    const b: SetupView[] = [];
    const offA = followSetup(orchestrator, where, (v) => a.push(v));
    opened[0]!.tell({ type: "opened", run: null, firstLine: 0, lines: [], dropped: 0 });
    const offB = followSetup(orchestrator, where, (v) => b.push(v));
    expect(opened).toHaveLength(1);
    expect(b.at(-1)?.connection).toBe("live");
    offA();
    expect(opened[0]!.closed).toBe(false);
    offB();
    expect(opened[0]!.closed).toBe(true);
  });

  it("opens a refused follow again when a reader joins", () => {
    const { orchestrator, opened } = fake();
    const a: SetupView[] = [];
    const offA = followSetup(orchestrator, where, (v) => a.push(v));
    opened[0]!.tell({ type: "refused", code: "timeout" });
    expect(a.at(-1)?.connection).toBe("refused");
    const b: SetupView[] = [];
    const offB = followSetup(orchestrator, where, (v) => b.push(v));
    expect(opened).toHaveLength(2);
    expect(opened[0]!.closed).toBe(true);
    expect(b).toHaveLength(1);
    expect(b[0]!.connection).toBe("opening");
    opened[1]!.tell({ type: "opened", run: null, firstLine: 0, lines: [], dropped: 0 });
    expect(a.at(-1)?.connection).toBe("live");
    offA();
    offB();
  });

  it("leaves a refusal that will not pass, such as an unknown location, for the connection's return", () => {
    const { orchestrator, opened } = fake();
    const offA = followSetup(orchestrator, where, () => {});
    opened[0]!.tell({ type: "refused", code: "refused", reason: "not_found" });
    const offB = followSetup(orchestrator, where, () => {});
    expect(opened).toHaveLength(1);
    offA();
    offB();
  });
});
