// #2778 M5 (T064): a coordinator's queue in the feed, keyed by task `id`; the user reorders and
// cancels; nothing starts (contracts/client-api.md).
// And a session's waiting messages sent now (#3218), as the mock answers for a daemon.
import { applyChanges, changeFromWire, daemonId, projectId, sessionId, snapshotFromWire, type SessionInputView, type Snapshot } from "../src";
import { createMockApi } from "../src/mock";
import type { ProjectBoard, TaskRow } from "../src/generated/client-api";

const empty: Snapshot = { seq: 0, daemons: [], projects: [], locations: [], sessions: [] };

const task = (id: string, position: number, extra: Partial<TaskRow> = {}): TaskRow => ({
  id,
  coordinator: "c1",
  title: `task ${id}`,
  project: "remote:github.com/acme/a",
  phase: "todo",
  phase_since: 5,
  holds_slot: true,
  position,
  ...extra,
});

describe("the reducer over tasks (#2778 M5, T064)", () => {
  it("keys a task by id, even once it has a unit, and upserts in place", () => {
    const after = applyChanges(empty, [
      { seq: 1, kind: "upsert", entity: { type: "task", value: task("t1", 0) } },
      { seq: 2, kind: "upsert", entity: { type: "task", value: task("t2", 1) } },
      { seq: 3, kind: "upsert", entity: { type: "task", value: task("t1", 0, { phase: "implement", unit: "u9" }) } },
    ]);
    expect(after.tasks!.map((t) => [t.id, t.phase])).toEqual([
      ["t1", "implement"],
      ["t2", "todo"],
    ]);
    const gone = applyChanges(after, [{ seq: 4, kind: "remove", entity: { type: "task", id: "t1" } }]);
    expect(gone.tasks!.map((t) => t.id)).toEqual(["t2"]);
  });

  it("reads tasks from the wire snapshot and its changes", () => {
    const snap = snapshotFromWire({ epoch: 1, seq: 1, daemons: [], projects: [], locations: [], sessions: [], tasks: [task("t1", 0)] });
    expect(snap.tasks!.map((t) => t.id)).toEqual(["t1"]);
    const change = changeFromWire({ seq: 2, kind: "remove", entity: { type: "task", id: "t1" } });
    expect(change).toMatchObject({ kind: "remove", entity: { type: "task", id: "t1" } });
  });
});

describe("the reducer over the boards of the projects (#2814 FR-012)", () => {
  const board = (project: string, plan: number): ProjectBoard => ({
    project,
    limits: { plan, implement: 2, ci: 6, review_ship: 10 },
    rules: { max_ci_bounces: 3, return_overflow: 1, review_reminder_hours: 24, fast_path_label: "fast-path", no_checks_green: false, auto_start: false, max_waiting_in_plan: 1 },
    own: { limits: { plan } },
    global_cap: 8,
    require_approval: true,
  });

  it("keys a board by its project and replaces it in place", () => {
    const wire = { epoch: 1, seq: 1, daemons: [], projects: [], locations: [], sessions: [], project_boards: [board("a", 1), board("b", 2)] };
    const after = applyChanges(snapshotFromWire(wire), [
      changeFromWire({ seq: 2, kind: "upsert", entity: { type: "project_board", value: board("a", 5) } }),
      changeFromWire({ seq: 3, kind: "remove", entity: { type: "project_board", id: "b" } }),
    ]);
    expect(after.projectBoards).toEqual([board("a", 5)]);
  });

  it("keeps a word per project for what its workers' settings are (#2996)", () => {
    const mark = (project: string, revision: string) => ({ project, revision });
    const wire = { epoch: 1, seq: 1, daemons: [], projects: [], locations: [], sessions: [], worker_settings: [mark("a", "1.x"), mark("b", "2.y")] };
    const after = applyChanges(snapshotFromWire(wire), [
      changeFromWire({ seq: 2, kind: "upsert", entity: { type: "worker_settings", value: mark("a", "2.z") } }),
      changeFromWire({ seq: 3, kind: "remove", entity: { type: "worker_settings", id: "b" } }),
    ]);
    expect(after.workerSettings).toEqual([mark("a", "2.z")]);
  });
});

describe("the mock's queue (#2778 M5, T064)", () => {
  const seeded = async () => {
    const { api, control } = createMockApi();
    const made = await api.orchestrator.createCoordinator("api", [(await api.orchestrator.listProjectRegistry())[0]!.identity]);
    control.pushBatch(
      [task("t1", 0), task("t2", 1, { after: "t1" }), task("t3", 2), task("t4", 3, { phase: "implement", unit: "u1" })].map((t) => ({
        kind: "upsert" as const,
        entity: { type: "task" as const, value: { ...t, coordinator: made.id } },
      })),
    );
    return { api, id: made.id };
  };

  it("lists the queue in position order and refuses an unknown coordinator", async () => {
    const { api, id } = await seeded();
    expect((await api.orchestrator.listQueue(id)).map((t) => t.id)).toEqual(["t1", "t2", "t3", "t4"]);
    await expect(api.orchestrator.listQueue("nobody")).rejects.toMatchObject({ code: "not_found" });
  });

  it("reorders without starting anything and refuses a running task", async () => {
    const { api, id } = await seeded();
    await api.orchestrator.reorderQueueTask("t3", 0);
    const queue = await api.orchestrator.listQueue(id);
    expect(queue.sort((a, b) => a.position - b.position).map((t) => t.id)).toEqual(["t3", "t1", "t2", "t4"]);
    expect(queue.filter((t) => t.phase === "implement").map((t) => t.id)).toEqual(["t4"]);
    await expect(api.orchestrator.reorderQueueTask("t4", 0)).rejects.toMatchObject({ reason: "task_running" });
    await expect(api.orchestrator.reorderQueueTask("none", 0)).rejects.toMatchObject({ reason: "not_found" });
  });

  it("cancels a queued task, blocks its dependent and refuses a second cancel", async () => {
    const { api, id } = await seeded();
    expect((await api.orchestrator.cancelQueueTask("t1")).phase).toBe("cancelled");
    const two = (await api.orchestrator.listQueue(id)).find((t) => t.id === "t2")!;
    expect([two.phase, two.blocks]).toEqual(["todo", [{ cause: "dependency" }]]);
    await expect(api.orchestrator.cancelQueueTask("t1")).rejects.toMatchObject({ reason: "task_finished" });
  });
});

describe("a session's messages sent now (#3218)", () => {
  const ref = { daemon: daemonId("d1"), session: sessionId("d1-p1-l1-s1") };
  const waits = (id: number, more: object = {}) => ({ id, text: `m${id}`, pictures: [], ...more });
  const handed = (id: number) => ({ ...waits(id), when: "next_pause" as const });
  const busy = { phase: "busy", turn: 7, stop: "none" } as const;
  const start = (input: SessionInputView) => {
    const { api, control } = createMockApi();
    const seen: SessionInputView[] = [];
    const said: string[] = [];
    api.orchestrator.openTranscript({ ...ref, project: projectId("p1") }).onEvent((e) => {
      if (e.type === "input") seen.push(e.input);
      if (e.type === "entries") said.push(...e.entries.filter((x) => x.role === "user").map((x) => x.text));
    });
    control.setSessionInput(ref.session, input);
    return { api: api.orchestrator, said, now: () => seen.at(-1)! };
  };

  it("hands the named messages over in the queue's order, and the others keep waiting", async () => {
    const s = start({ turn: busy, hold: true, queue: [waits(1), waits(2), waits(3)], handed: [] });
    await s.api.sendNow(ref, [3, 1]);
    expect(s.now()).toEqual({ turn: busy, hold: true, queue: [waits(2)], handed: [handed(1), handed(3)] });
    await s.api.sendNow(ref, [2]);
    expect(s.now()).toEqual({ turn: busy, hold: false, queue: [], handed: [handed(1), handed(3), handed(2)] });
  });

  it("starts a turn with no turn open: the message is in the transcript and the others stay on hold", async () => {
    const s = start({ turn: { phase: "idle" }, hold: true, queue: [waits(1), waits(2)], handed: [] });
    await s.api.sendNow(ref, [2]);
    expect(s.said).toEqual(["m2"]);
    expect(s.now()).toMatchObject({ hold: true, queue: [waits(1)], handed: [] });
  });

  it("refuses one that is gone and takes one already handed over as done", async () => {
    const s = start({ turn: busy, hold: false, queue: [waits(2)], handed: [handed(1)] });
    await expect(s.api.sendNow(ref, [9])).rejects.toMatchObject({ code: "refused", reason: "queue_gone" });
    await expect(s.api.sendNow(ref, [8, 9])).rejects.toMatchObject({ reason: "queue_gone" });
    await expect(s.api.sendNow(ref, [1])).resolves.toBeUndefined();
    await s.api.sendNow(ref, [9, 2]);
    expect(s.now().handed).toEqual([handed(1), handed(2)]);
  });

  it("refuses one slash command during a turn, and skips it among several", async () => {
    const s = start({ turn: busy, hold: false, queue: [waits(1, { between_turns: true }), waits(2)], handed: [] });
    await expect(s.api.sendNow(ref, [1])).rejects.toMatchObject({ reason: "needs_turn_end" });
    await expect(s.api.sendNow(ref, [1, 9])).rejects.toMatchObject({ reason: "needs_turn_end" });
    await s.api.sendNow(ref, [1, 2]);
    expect(s.now()).toMatchObject({ queue: [waits(1, { between_turns: true })], handed: [handed(2)] });
  });

  it("refuses with a daemon that has no `handed`, and with an agent that does not run", async () => {
    const old = start({ turn: busy, hold: false, queue: [waits(1)] });
    await expect(old.api.sendNow(ref, [1])).rejects.toMatchObject({ reason: "send_now_outdated" });
    const stopped = start({ turn: { phase: "not_running" }, hold: true, queue: [waits(1)], handed: [] });
    await expect(stopped.api.sendNow(ref, [1])).rejects.toMatchObject({ reason: "session_not_running" });
  });

  it("returns a message handed over to an agent that is stopped, marked and on hold, ahead of the others", async () => {
    const s = start({ turn: busy, hold: false, queue: [waits(2)], handed: [handed(1)] });
    await s.api.stopSession(ref);
    expect(s.now()).toEqual({ turn: { phase: "not_running" }, hold: true, queue: [waits(1, { unsure: true }), waits(2)], handed: [] });
    // An edited message is a new one: the mark goes.
    await s.api.editQueued(ref, 1, { text: "better", keep: [], pictures: 0 });
    expect(s.now().queue[0]).toEqual({ id: 1, text: "better", pictures: [] });
  });

  it("gives a message handed over to the agent once after a stop", async () => {
    const s = start({ turn: busy, hold: false, queue: [waits(2)], handed: [handed(1)] });
    await s.api.stopTurn(ref, 7);
    await new Promise((r) => setTimeout(r, 0));
    expect(s.said).toEqual(["m1"]);
    expect(s.now()).toEqual({ turn: { phase: "idle" }, hold: true, queue: [waits(2)], handed: [] });
  });
});

describe("a session's interrupt and send now (#3218)", () => {
  const ref = { daemon: daemonId("d1"), session: sessionId("d1-p1-l1-s1") };
  const waits = (id: number) => ({ id, text: `m${id}`, pictures: [] });
  const handed = (id: number, when: "next" | "next_pause" = "next_pause") => ({ ...waits(id), when });
  const busy = { phase: "busy", turn: 7, stop: "none" } as const;
  const start = (input: SessionInputView) => {
    const { api, control } = createMockApi();
    const seen: SessionInputView[] = [];
    const said: string[] = [];
    let interrupted = 0;
    api.orchestrator.openTranscript({ ...ref, project: projectId("p1") }).onEvent((e) => {
      if (e.type === "input") seen.push(e.input);
      if (e.type !== "entries") return;
      said.push(...e.entries.filter((x) => x.role === "user").map((x) => x.text));
      interrupted += e.entries.filter((x) => x.interrupted).length;
    });
    control.setSessionInput(ref.session, { interrupt_and_send: true, ...input });
    return { api: api.orchestrator, said, interrupted: () => interrupted, now: () => seen.at(-1)!, pushes: () => seen.length };
  };
  const settle = () => new Promise((r) => setTimeout(r, 0));

  it("interrupts, gives the named message once and puts the others on hold", async () => {
    const s = start({ turn: busy, hold: false, queue: [waits(1), waits(2), waits(3)], handed: [] });
    await s.api.interruptAndSend(ref, 7, 2);
    await settle();
    expect(s.interrupted()).toBe(1);
    expect(s.said).toEqual(["m2"]);
    expect(s.now()).toMatchObject({ turn: { phase: "idle" }, hold: true, queue: [waits(1), waits(3)], handed: [] });
  });

  it("only interrupts for one already handed over", async () => {
    const s = start({ turn: busy, hold: false, queue: [], handed: [handed(1)] });
    await s.api.interruptAndSend(ref, 7, 1);
    await settle();
    expect(s.said).toEqual(["m1"]);
    expect(s.now()).toMatchObject({ hold: false, queue: [], handed: [] });
  });

  it.each([
    ["turn_ended", 6, 2],
    ["queue_gone", 7, 9],
  ])("refuses with %s and changes nothing", async (reason, turn, entry) => {
    const s = start({ turn: busy, hold: false, queue: [waits(2)], handed: [] });
    const before = s.pushes();
    await expect(s.api.interruptAndSend(ref, turn, entry)).rejects.toMatchObject({ code: "refused", reason });
    await settle();
    expect([s.pushes(), s.interrupted()]).toEqual([before, 0]);
  });

  it("refuses with a daemon that does not know it", async () => {
    const s = start({ turn: busy, hold: false, queue: [waits(2)], handed: [], interrupt_and_send: false });
    await expect(s.api.interruptAndSend(ref, 7, 2)).rejects.toMatchObject({ reason: "send_now_outdated" });
  });

  it("does nothing for the message whose own turn is open", async () => {
    const s = start({ turn: busy, hold: false, queue: [waits(2)], handed: [handed(1, "next")] });
    const before = s.pushes();
    await s.api.interruptAndSend(ref, 7, 1);
    await settle();
    expect([s.pushes(), s.interrupted()]).toEqual([before, 0]);
  });
});
