// #2061 M6a2: the setup view's pure reducer: opening replaces, a new run starts its output again, a batch
// continues the lines held, a repeat is dropped, a hole is flagged, and a long output keeps its tail.
import type { SetupRun } from "@micold/protocol";
import {
  initialSetup,
  MAX_LINES,
  newFailure,
  onSetupEvent,
} from "../../../../src/features/workspaces/setup/run";

const run = (id: number, state: SetupRun["state"] = "running"): SetupRun => ({
  id,
  command: "c",
  state,
  startedAt: 1,
  outputLines: 0,
});
const lines = (from: number, count: number) =>
  Array.from({ length: count }, (_, i) => `l${from + i}`);

describe("setup view reducer", () => {
  it("opening replaces what is held and goes live", () => {
    const held = onSetupEvent(initialSetup(), {
      type: "opened",
      run: run(1),
      firstLine: 0,
      lines: ["a"],
      dropped: 0,
    });
    const again = onSetupEvent(held, {
      type: "opened",
      run: run(2),
      firstLine: 3,
      lines: ["x"],
      dropped: 3,
    });
    expect(again).toMatchObject({
      run: { id: 2 },
      lines: ["x"],
      first: 3,
      dropped: true,
      connection: "live",
    });
  });

  it("appends a batch that continues, ignores the part already held, and flags a hole", () => {
    let view = onSetupEvent(initialSetup(), {
      type: "opened",
      run: run(1),
      firstLine: 0,
      lines: ["a", "b"],
      dropped: 0,
    });
    view = onSetupEvent(view, {
      type: "output",
      run: 1,
      firstLine: 2,
      lines: ["c"],
      dropped: 0,
    });
    view = onSetupEvent(view, {
      type: "output",
      run: 1,
      firstLine: 1,
      lines: ["b", "c", "d"],
      dropped: 0,
    });
    expect(view.lines).toEqual(["a", "b", "c", "d"]);
    expect(view.dropped).toBe(false);
    view = onSetupEvent(view, {
      type: "output",
      run: 1,
      firstLine: 9,
      lines: ["z"],
      dropped: 0,
    });
    expect(view).toMatchObject({ lines: ["z"], first: 9, dropped: true });
  });

  it("a change to another run starts its output again; a change of the same run keeps it", () => {
    let view = onSetupEvent(initialSetup(), {
      type: "opened",
      run: run(1),
      firstLine: 0,
      lines: ["a"],
      dropped: 0,
    });
    view = onSetupEvent(view, { type: "changed", run: run(1, "succeeded") });
    expect(view).toMatchObject({ run: { state: "succeeded" }, lines: ["a"] });
    view = onSetupEvent(view, { type: "changed", run: run(2) });
    expect(view).toMatchObject({ run: { id: 2 }, lines: [], first: 0 });
    view = onSetupEvent(view, {
      type: "output",
      run: 2,
      firstLine: 0,
      lines: ["n"],
      dropped: 0,
    });
    expect(view.lines).toEqual(["n"]);
    view = onSetupEvent(view, { type: "changed", run: null });
    expect(view).toMatchObject({ run: null, lines: [] });
  });

  it("keeps the tail of a long output and says earlier lines are gone", () => {
    const view = onSetupEvent(initialSetup(), {
      type: "opened",
      run: run(1),
      firstLine: 0,
      lines: lines(0, MAX_LINES + 5),
      dropped: 0,
    });
    expect(view.lines).toHaveLength(MAX_LINES);
    expect(view).toMatchObject({ first: 5, dropped: true });
    expect(view.lines[0]).toBe("l5");
  });

  it("records a refusal and a lost connection", () => {
    const refused = onSetupEvent(initialSetup(), {
      type: "refused",
      code: "refused",
      reason: "busy",
    });
    expect(refused).toMatchObject({
      connection: "refused",
      refused: { code: "refused", reason: "busy" },
    });
    expect(onSetupEvent(refused, { type: "disconnected" }).connection).toBe(
      "disconnected",
    );
  });
});

describe("newFailure (#2061 M6a2b T218)", () => {
  const live = (r: SetupRun | null) => ({ ...initialSetup(), run: r, connection: "live" as const });

  it("tells nothing until the follow is live, then takes a failure already there as seen", () => {
    expect(newFailure(null, initialSetup())).toEqual({ seen: null, failed: null });
    const first = newFailure(null, live(run(1, "failed")));
    expect(first.failed).toBeNull();
    expect(newFailure(first.seen, live(run(1, "failed"))).failed).toBeNull();
  });

  it("tells a run that fails after the follow went live, once", () => {
    const opened = newFailure(null, live(run(2)));
    const failed = newFailure(opened.seen, live(run(2, "failed")));
    expect(failed.failed?.id).toBe(2);
    expect(newFailure(failed.seen, live(run(2, "failed"))).failed).toBeNull();
    expect(newFailure(failed.seen, live(run(3, "failed"))).failed?.id).toBe(3);
  });

  it("tells nothing for a run that succeeds or while the follow is down", () => {
    const opened = newFailure(null, live(null));
    expect(newFailure(opened.seen, live(run(4, "succeeded"))).failed).toBeNull();
    expect(newFailure(opened.seen, { ...live(run(4, "failed")), connection: "disconnected" }).failed).toBeNull();
  });
});
