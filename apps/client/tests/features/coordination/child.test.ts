// #2778 M4 (T047): the orders and sets the coordinator pages and the shell select from the feed.
import type { ChildRow, CoordinatorView, QuestionRow } from "@micold/protocol";
import {
  inboxQuestions,
  needsYouCounts,
  needsYouQuestions,
  prLabel,
  questionsToNotify,
  sortChildren,
} from "../../../src/features/coordination/child";

const child = (
  unit: string,
  state: ChildRow["state"],
  last_activity: number,
  coordinator = "c1",
): ChildRow => ({
  unit,
  coordinator,
  project: "remote:github.com/acme/a",
  workspace: ["api", "web"],
  state,
  last_activity,
  prs: [],
  ready_to_close: false,
});

const question = (
  request_id: string,
  over: Partial<QuestionRow> = {},
): QuestionRow => ({
  request_id,
  coordinator: "c1",
  asker_session: "w1",
  subject: "Base?",
  body: "",
  options: [],
  created_at: 1,
  escalated: true,
  status: "pending",
  ...over,
});

const coordinator = (id: string, state = "running"): CoordinatorView =>
  ({
    id,
    name: id,
    projects: [],
    runtime: { state, attempts: 0 },
    needs_you: 0,
  }) as unknown as CoordinatorView;

describe("sortChildren (FR-021, FR-024, US3 s7)", () => {
  it("puts the ones needing the user first, then the newest activity, finished last, only the coordinator's", () => {
    const rows = [
      child("old", "working", 1),
      child("done", "done", 99),
      child("new", "working", 5),
      child("ask", "waiting_on_user", 0),
      child("other", "working", 50, "c2"),
    ];
    expect(sortChildren(rows, "c1").map((c) => c.unit)).toEqual([
      "ask",
      "new",
      "old",
      "done",
    ]);
  });

  it("keeps the feed's order on a tie", () => {
    expect(
      sortChildren([child("a", "working", 1), child("b", "working", 1)]).map(
        (c) => c.unit,
      ),
    ).toEqual(["a", "b"]);
  });

  it("labels a pull request by project and repository", () => {
    expect(prLabel("a", "api", 12)).toBe("a/api #12");
  });
});

describe("needsYouQuestions (FR-032, US4 s5, US6)", () => {
  it("lists pending escalated questions, and every pending one of a failed or removed coordinator", () => {
    const snapshot = {
      coordinators: [coordinator("c1"), coordinator("c2", "failed")],
      questions: [
        question("q1"),
        question("q2", { escalated: false }),
        question("q3", { coordinator: "c2", escalated: false }),
        question("q4", { status: "answered" }),
      ],
    };
    expect(needsYouQuestions(snapshot).map((q) => q.request_id)).toEqual([
      "q1",
      "q3",
    ]);
    expect(needsYouQuestions(snapshot, "c1").map((q) => q.request_id)).toEqual([
      "q1",
    ]);
    expect([...needsYouCounts(snapshot)]).toEqual([
      ["c1", 1],
      ["c2", 1],
    ]);
  });

  it.each(["starting", "recovering", "not_started", "removing"])(
    "a %s coordinator cannot answer, so its pending questions wait for the user",
    (state) => {
      const snapshot = {
        coordinators: [coordinator("c1", state)],
        questions: [question("q1", { escalated: false })],
      };
      expect(needsYouQuestions(snapshot).map((q) => q.request_id)).toEqual([
        "q1",
      ]);
    },
  );

  it("the inbox keeps answered and asker-gone questions after the waiting ones and drops dismissed ones", () => {
    const snapshot = {
      coordinators: [coordinator("c1")],
      questions: [
        question("q1", { status: "answered", created_at: 2 }),
        question("q2", { created_at: 3 }),
        question("q3", { status: "asker_gone" }),
        question("q4", { status: "dismissed" }),
      ],
    };
    expect(inboxQuestions(snapshot, "c1").map((q) => q.request_id)).toEqual([
      "q2",
      "q1",
      "q3",
    ]);
  });
});

describe("questionsToNotify (US9, FR-044)", () => {
  it("returns each question once", () => {
    const seen = new Set<string>();
    const first = questionsToNotify(seen, [question("q1")]);
    expect(first.map((q) => q.request_id)).toEqual(["q1"]);
    for (const q of first) seen.add(q.request_id);
    expect(
      questionsToNotify(seen, [question("q1"), question("q2")]).map(
        (q) => q.request_id,
      ),
    ).toEqual(["q2"]);
  });
});
