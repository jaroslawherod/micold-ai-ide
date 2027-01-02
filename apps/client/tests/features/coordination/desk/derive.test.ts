// #2989 FR-004, FR-009 to FR-011 (data-model.md): what the desk's parts show, derived from the snapshot.
import type { ChildRow, CoordinatorView, Project, QuestionRow, Snapshot, TaskRow } from "@micold/protocol";
import { needsYouCounts } from "../../../../src/features/coordination/child";
import { needsYouItems, queueOf, unfinishedWorkers, workerTitle, workersSummary } from "../../../../src/features/coordination/desk/derive";

const PROJECT = "remote:github.com/acme/app";
const task = (id: string, over: Partial<TaskRow> = {}): TaskRow => ({ id, coordinator: "c1", title: `Task ${id}`, project: PROJECT, phase: "todo", phase_since: 1, holds_slot: false, position: 0, ...over });
const child = (unit: string, over: Partial<ChildRow> = {}): ChildRow => ({ unit, coordinator: "c1", project: PROJECT, workspace: [], state: "working", last_activity: 0, prs: [], ready_to_close: false, ...over });
const question = (request_id: string, created_at: number, over: Partial<QuestionRow> = {}): QuestionRow =>
  ({ request_id, coordinator: "c1", asker_session: "s", subject: request_id, body: "", options: [], created_at, escalated: true, status: "pending", ...over }) as QuestionRow;
const snapshot = (over: Partial<Snapshot>): Snapshot => ({ coordinators: [{ id: "c1", name: "one", runtime: { state: "running" } } as CoordinatorView], questions: [], tasks: [], children: [], ...over }) as Snapshot;

describe("needsYouItems", () => {
  const overdue = (id: string, since: number, over: Partial<TaskRow> = {}) => task(id, { phase: "review_ship", phase_since: since, review_overdue: true, ...over } as Partial<TaskRow>);
  const snap = snapshot({
    questions: [
      question("late", 9),
      question("gone-2", 8, { status: "asker_gone" }),
      question("early", 2),
      question("gone-1", 1, { status: "asker_gone" }),
      question("answered", 1, { status: "answered" }),
      question("coordinators", 1, { escalated: false }),
      question("other", 1, { coordinator: "c2" }),
    ],
    tasks: [overdue("t2", 5), overdue("t1", 3), task("t0"), overdue("t9", 1, { coordinator: "c2" })],
  });

  it("lists questions, then overdue items, each oldest first", () => {
    const { items } = needsYouItems(snap, "c1");
    expect(items.map((i) => (i.kind === "question" ? i.question.request_id : i.task.id))).toEqual(["early", "late", "t1", "t2"]);
  });

  it("counts what the badge counts", () => {
    expect(needsYouItems(snap, "c1").count).toBe(4);
    expect(needsYouItems(snap, "c1").count).toBe(needsYouCounts(snap).get("c1"));
  });

  it("keeps questions whose asker stopped apart, oldest first", () => {
    expect(needsYouItems(snap, "c1").gone.map((q) => q.request_id)).toEqual(["gone-1", "gone-2"]);
  });

  it("is empty before the first snapshot", () => {
    expect(needsYouItems(null, "c1")).toEqual({ items: [], workers: [], gone: [], count: 0 });
  });
});

describe("queueOf", () => {
  it("puts run-first tasks first by their place, then the rest by position", () => {
    const tasks = [
      task("p2", { position: 2 }),
      task("f2", { position: 3, first: { place: 2 } } as Partial<TaskRow>),
      task("p1", { position: 1, hold: { by: "u", since: 1 } } as unknown as Partial<TaskRow>),
      task("f1", { position: 4, first: { place: 1 } } as Partial<TaskRow>),
      task("p0", { position: 0, blocks: [{}] } as unknown as Partial<TaskRow>),
      task("started", { phase: "implement" }),
      task("started-blocked", { phase: "plan", blocks: [{}] } as unknown as Partial<TaskRow>),
      task("other", { coordinator: "c2" }),
    ];
    expect(queueOf(snapshot({ tasks }), "c1").map((q) => [q.task.id, q.first, q.hold, q.blocked])).toEqual([
      ["f1", true, false, false],
      ["f2", true, false, false],
      ["p0", false, false, true],
      ["p1", false, true, false],
      ["p2", false, false, false],
    ]);
  });
});

describe("workers", () => {
  const kept = { state: "kept" } as ChildRow["pod"];
  const children = [
    child("w", { state: "working" }),
    child("kept", { state: "working", pod: kept }),
    child("asks", { state: "waiting_on_user" }),
    child("ready", { state: "ready_for_review" }),
    child("ready-kept", { state: "ready_for_review", pod: kept }),
    child("failed", { state: "failed" }),
    child("stopped", { state: "stopped" }),
    child("done", { state: "done" }),
    child("done-kept", { state: "done", pod: kept }),
    child("other", { coordinator: "c2" }),
  ];

  it("counts each unfinished worker once, waiting before ready before working", () => {
    expect(workersSummary(snapshot({ children }), "c1")).toEqual({ any: true, total: 8, waiting: 4, ready: 1, working: 1 });
    expect(unfinishedWorkers(snapshot({ children }), "c1")).toBe(8);
  });

  it("counts a worker of an open task without a pod by what it does (#2968 FR-012)", () => {
    const without_pod = { since: 1 };
    const children = [child("a", { pod: { state: "running", without_pod } }), child("b", { state: "done", pod: { state: "kept", without_pod } })];
    expect(workersSummary(snapshot({ children }), "c1")).toMatchObject({ total: 2, waiting: 1, working: 1 });
    // One on hold does not work.
    const tasks = [task("t", { unit: "a", hold: { by: { kind: "coordinator" }, since: 1 } } as Partial<TaskRow>)];
    expect(workersSummary(snapshot({ children, tasks }), "c1")).toMatchObject({ total: 2, waiting: 1, working: 0 });
  });

  it("knows a coordinator without workers from one whose workers all finished", () => {
    expect(workersSummary(snapshot({ children: [child("d", { state: "done" })] }), "c1")).toMatchObject({ any: true, total: 0 });
    expect(workersSummary(snapshot({}), "c1").any).toBe(false);
  });

  it("titles a worker by its task, else by its project", () => {
    const projects = [{ id: "p", name: "App", identity: PROJECT }] as unknown as Project[];
    expect(workerTitle(child("w"), [task("t", { unit: "w", title: "Fix it" })], projects)).toBe("Fix it");
    expect(workerTitle(child("x"), [task("t", { unit: "w" })], projects)).toBe("App");
  });
});
