// #2778 M3 (T042): a coordinator's questions in the feed, keyed by `request_id`
// (contracts/client-api.md, *Feed*).
import { applyChanges, changeFromWire, snapshotFromWire, type Snapshot } from "../src";
import type { QuestionRow } from "../src/generated/client-api";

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
