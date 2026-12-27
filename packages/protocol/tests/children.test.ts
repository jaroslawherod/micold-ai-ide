// #2778 M4 (T048): a coordinator's children in the feed, keyed by `unit`; a change never moves a
// stored row (contracts/client-api.md, *Feed*).
import { applyChanges, changeFromWire, snapshotFromWire, type Snapshot } from "../src";
import { createMockApi } from "../src/mock";
import type { ChildRow, QuestionRow } from "../src/generated/client-api";

const empty: Snapshot = { seq: 0, daemons: [], projects: [], locations: [], sessions: [] };

const child = (unit: string, last_activity = 1, state: ChildRow["state"] = "working"): ChildRow => ({
  unit,
  coordinator: "c1",
  session: `s-${unit}`,
  project: "remote:github.com/acme/a",
  workspace: ["a"],
  state,
  last_activity,
  prs: [],
  ready_to_close: false,
});

const question = (request_id: string, status: QuestionRow["status"] = "pending"): QuestionRow => ({
  request_id,
  coordinator: "c1",
  asker_session: "s-u1",
  asker_unit: "u1",
  subject: "Which base?",
  body: "",
  options: ["main", "next"],
  created_at: 1,
  escalated: true,
  status,
});

describe("the reducer over children (#2778 M4, T048)", () => {
  it("keys a child by unit: upserts in place, after its key, and removes", () => {
    const after = applyChanges(empty, [
      { seq: 1, kind: "upsert", entity: { type: "child", value: child("u1") } },
      { seq: 2, kind: "upsert", entity: { type: "child", value: child("u2") } },
      { seq: 3, kind: "upsert", entity: { type: "child", value: child("u3") }, afterKey: "u1" },
    ]);
    expect(after.children!.map((c) => c.unit)).toEqual(["u1", "u3", "u2"]);
    const gone = applyChanges(after, [{ seq: 4, kind: "remove", entity: { type: "child", id: "u3" } }]);
    expect(gone.children!.map((c) => c.unit)).toEqual(["u1", "u2"]);
  });

  it("a changed last_activity or state does not move a stored row", () => {
    const start = applyChanges(empty, [
      { seq: 1, kind: "upsert", entity: { type: "child", value: child("u1", 1) } },
      { seq: 2, kind: "upsert", entity: { type: "child", value: child("u2", 2) } },
    ]);
    const after = applyChanges(start, [{ seq: 3, kind: "upsert", entity: { type: "child", value: child("u1", 99, "waiting_on_user") } }]);
    expect(after.children!.map((c) => [c.unit, c.last_activity, c.state])).toEqual([
      ["u1", 99, "waiting_on_user"],
      ["u2", 2, "working"],
    ]);
  });

  it("children and questions never collide on their keys", () => {
    const after = applyChanges(empty, [
      { seq: 1, kind: "upsert", entity: { type: "child", value: { ...child("u1"), question: "q1" } } },
      { seq: 2, kind: "upsert", entity: { type: "question", value: question("q1") } },
      { seq: 3, kind: "upsert", entity: { type: "question", value: question("q1", "answered") } },
    ]);
    expect(after.children).toHaveLength(1);
    expect(after.questions!.map((q) => q.status)).toEqual(["answered"]);
  });

  it("maps the row from the wire", () => {
    const snap = snapshotFromWire({ epoch: 1, seq: 1, daemons: [], projects: [], locations: [], sessions: [], children: [child("u1")] });
    expect(snap.children).toHaveLength(1);
    expect(changeFromWire({ seq: 2, kind: "remove", entity: { type: "child", id: "u1" } })).toEqual({ seq: 2, kind: "remove", entity: { type: "child", id: "u1" } });
  });
});

describe("the mock's children and answers (#2778 M4, T050)", () => {
  const seeded = async () => {
    const { api, control } = createMockApi();
    const made = await api.orchestrator.createCoordinator("api", [(await api.orchestrator.listProjectRegistry())[0]!.identity]);
    control.pushBatch([
      { kind: "upsert", entity: { type: "child", value: { ...child("u1"), coordinator: made.id } } },
      { kind: "upsert", entity: { type: "question", value: { ...question("q1"), coordinator: made.id } } },
      { kind: "upsert", entity: { type: "question", value: { ...question("q2", "asker_gone"), coordinator: made.id } } },
    ]);
    return { api, id: made.id };
  };

  it("lists a coordinator's children and refuses an unknown one", async () => {
    const { api, id } = await seeded();
    expect((await api.orchestrator.listChildren(id)).map((c) => c.unit)).toEqual(["u1"]);
    await expect(api.orchestrator.listChildren("nobody")).rejects.toMatchObject({ code: "not_found" });
  });

  it("the first answer wins; a dismiss only closes an asker-gone question", async () => {
    const { api } = await seeded();
    await expect(api.orchestrator.answerQuestion("q1", { option: "later" })).rejects.toMatchObject({ reason: "invalid_answer" });
    const answered = await api.orchestrator.answerQuestion("q1", { option: "main" });
    expect([answered.status, answered.answer]).toEqual(["answered", "main"]);
    await expect(api.orchestrator.answerQuestion("q1", { text: "next" })).rejects.toMatchObject({ reason: "already_answered" });
    await expect(api.orchestrator.dismissQuestion("q1")).rejects.toMatchObject({ reason: "question_closed" });
    expect((await api.orchestrator.dismissQuestion("q2")).status).toBe("dismissed");
  });
});
