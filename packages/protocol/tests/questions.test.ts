// #2778 M3 (T042): a coordinator's questions in the feed, keyed by `request_id`
// (contracts/client-api.md, *Feed*).
import { ApiError, applyChanges, changeFromWire, snapshotFromWire, type Change, type DaemonId, type SessionId, type Snapshot } from "../src";
import { createMockApi } from "../src/mock";
import type { QuestionRow, TaskRow } from "../src/generated/client-api";

const empty: Snapshot = { seq: 0, daemons: [], projects: [], locations: [], sessions: [] };

const question = (request_id: string, status: QuestionRow["status"] = "pending"): QuestionRow => ({
  request_id,
  coordinator: "c1",
  asker_session: "w1",
  subject: "Which base?",
  body: "",
  options: [],
  created_at: 1,
  escalated: false,
  status,
});

describe("the reducer over questions (#2778 M3, T042)", () => {
  it("keys a question by request_id: upserts in place, after its key, and removes", () => {
    const after = applyChanges(empty, [
      { seq: 1, kind: "upsert", entity: { type: "question", value: question("q1") } },
      { seq: 2, kind: "upsert", entity: { type: "question", value: question("q2") } },
      { seq: 3, kind: "upsert", entity: { type: "question", value: question("q3") }, afterKey: "q1" },
      { seq: 4, kind: "upsert", entity: { type: "question", value: question("q1", "answered") } },
    ]);
    expect(after.questions!.map((q) => q.request_id)).toEqual(["q1", "q3", "q2"]);
    expect(after.questions![0]!.status).toBe("answered");
    const gone = applyChanges(after, [{ seq: 5, kind: "remove", entity: { type: "question", id: "q3" } }]);
    expect(gone.questions!.map((q) => q.request_id)).toEqual(["q1", "q2"]);
  });

  it("maps the row from the wire", () => {
    const snap = snapshotFromWire({ epoch: 1, seq: 1, daemons: [], projects: [], locations: [], sessions: [], questions: [question("q1")] });
    expect(snap.questions).toHaveLength(1);
    expect(changeFromWire({ seq: 2, kind: "remove", entity: { type: "question", id: "q1" } })).toEqual({ seq: 2, kind: "remove", entity: { type: "question", id: "q1" } });
  });
});

describe("the bounce limit's question in the fake backend (BUG-2936)", () => {
  it("its answer sets the item's count to 0 and takes the mark, as the orchestrator does", async () => {
    const { api, control } = createMockApi();
    const task = { id: "t1", coordinator: "c1", title: "one", project: "p", phase: "implement", phase_since: 1, holds_slot: true, position: 0, unit: "u1", bounces: 3, blocks: [{ cause: "bounce_limit" }, { cause: "question" }] } as TaskRow;
    control.pushBatch([
      { kind: "upsert", entity: { type: "task", value: task } },
      { kind: "upsert", entity: { type: "question", value: { ...question("q1"), asker_unit: "u1", options: ["Go on"], user_only: true } } },
    ]);
    const seen: Change[] = [];
    api.orchestrator.subscribe(0, (batch) => seen.push(...batch));
    const answered = await api.orchestrator.answerQuestion("q1", { text: "go on, raise the timeout" });
    expect(answered).toMatchObject({ status: "answered", user_only: true, answer: "go on, raise the timeout" });
    const after = seen.flatMap((c) => (c.kind === "upsert" && c.entity.type === "task" ? [c.entity.value] : [])).at(-1)!;
    expect(after.bounces ?? 0).toBe(0);
    expect(after.blocks).toEqual([{ cause: "question" }]);
  });
});

describe("the worker of a task on hold in the fake backend (#2956)", () => {
  it("is not started, and gets no input, until its task goes on", async () => {
    const { api, control } = createMockApi();
    const task = { id: "t1", coordinator: "c1", title: "one", project: "p", phase: "implement", phase_since: 1, holds_slot: false, position: 0, unit: "u1", session: "s1" } as TaskRow;
    const put = (value: TaskRow) => control.pushBatch([{ kind: "upsert", entity: { type: "task", value } }]);
    const ref = { daemon: "d1" as DaemonId, session: "s1" as SessionId };
    const wakes = () => [api.orchestrator.sendPrompt(ref, "go"), api.orchestrator.restartSession(ref), api.orchestrator.startWorkerSession("u1")];
    put({ ...task, hold: { since: 1, by: { kind: "user", name: "you" } } });
    for (const call of wakes()) await expect(call).rejects.toMatchObject({ code: "refused", reason: "on_hold" });
    put({ ...task, waits_since: 2 });
    for (const call of wakes()) await expect(call).rejects.toMatchObject({ code: "refused", reason: "waits_for_room" });
    // Drafts are typed into the session of their location.
    const snapshot = await api.orchestrator.getSnapshot();
    const at = snapshot.locations.find((l) => snapshot.sessions.some((s) => s.locationId === l.id))!;
    const there = snapshot.sessions.find((s) => s.locationId === at.id)!;
    const send = () => api.orchestrator.sendReview("d1" as DaemonId, at.projectId, at.id);
    await expect(send()).rejects.toMatchObject({ code: "refused", reason: "invalid_input" });
    put({ ...task, session: there.id, waits_since: 2 });
    await expect(send()).rejects.toMatchObject({ code: "refused", reason: "waits_for_room" });
  });
});
