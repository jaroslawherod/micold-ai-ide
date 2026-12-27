// #2778 M5 (T064): a coordinator's queue in the feed, keyed by task `id`; the user reorders and
// cancels; nothing starts (contracts/client-api.md).
import { applyChanges, changeFromWire, snapshotFromWire, type Snapshot } from "../src";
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
