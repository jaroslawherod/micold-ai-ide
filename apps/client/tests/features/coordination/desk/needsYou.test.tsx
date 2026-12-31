// #2989 US2 s1 to s3, s7, FR-009: what waits for the user beside the chat, answered in place.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type QuestionRow } from "@micold/protocol";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { childRow, openDesk, press, PROJECT, push, questionRow, run, taskRow, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

async function desk() {
  const { mock, ids } = await withCoordinators("alpha");
  const id = ids.alpha!;
  await openDesk(mock, { id });
  await run(mock, id);
  const ask = (request_id: string, over: Partial<QuestionRow> = {}) => push(mock, { type: "question", value: questionRow(id, request_id, over) });
  return { mock, id, ask, sent: jest.spyOn(mock.api.orchestrator, "answerQuestion") };
}
const section = () => within(screen.getByTestId("coordinator-needs-you"));
const cards = () => section().queryAllByTestId(/^(question|needs-you-review)-[a-z]+\d$/).map((n) => n.props.testID as string);

it("says when nothing waits", async () => {
  await desk();
  expect(section().getByTestId("needs-you-empty")).toHaveTextContent(en["coordinator.page.needsYouEmpty"]);
  expect(section().queryByTestId("needs-you-count")).toBeNull();
});

it("lists questions, then overdue items, each oldest first, then those whose asker stopped; counts the first two", async () => {
  const { mock, id, ask } = await desk();
  await ask("gone1", { status: "asker_gone", created_at: 1 });
  await ask("new2", { created_at: 20 });
  await ask("old1", { created_at: 10 });
  await push(mock, { type: "task", value: taskRow(id, "late2", { phase: "review_ship", review_overdue: true, phase_since: 9 }) }, { type: "task", value: taskRow(id, "late1", { phase: "review_ship", review_overdue: true, phase_since: 5 }) });
  expect(cards()).toEqual(["question-old1", "question-new2", "needs-you-review-late1", "needs-you-review-late2", "question-gone1"]);
  expect(section().getByTestId("needs-you-count")).toHaveTextContent("4");
  expect(screen.getByTestId("coordinator-row-badge-alpha")).toHaveTextContent("4");
});

it("says who asked and when: the worker by its task, else the coordinator", async () => {
  const { mock, id, ask } = await desk();
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "task", value: taskRow(id, "t1", { unit: "u1", phase: "implement", title: "Composer" }) });
  await ask("q1", { asker_unit: "u1" });
  await ask("q2", { asker_unit: undefined });
  expect(section().getByTestId("question-from-q1")).toHaveTextContent("Composer");
  expect(section().getByTestId("question-from-q2")).toHaveTextContent(en["desk.asker.coordinator"]);
  expect(section().getByTestId("question-time-q1")).toBeTruthy();
});

it("answers with an option in one press; the card and both counts go", async () => {
  const { ask, sent } = await desk();
  await ask("q1", { options: ["main", "next"] });
  expect(section().queryByTestId("question-own-q1")).toBeNull();
  await act(async () => void fireEvent.press(screen.getByLabelText("Answer main")));
  expect(sent).toHaveBeenCalledWith("q1", { option: "main" });
  expect(cards()).toEqual([]);
  expect(section().queryByTestId("needs-you-count")).toBeNull();
  expect(screen.queryByTestId("coordinator-row-badge-alpha")).toBeNull();
});

it("takes an answer in the user's own words behind its action, and never only whitespace", async () => {
  const { ask, sent } = await desk();
  await ask("q1", { options: ["Go on"], user_only: true });
  expect(screen.queryByTestId("question-text-q1")).toBeNull();
  await press("question-own-q1");
  await act(async () => void fireEvent.changeText(screen.getByTestId("question-text-q1"), "  "));
  await press("question-send-q1");
  expect(sent).not.toHaveBeenCalled();
  await act(async () => void fireEvent.changeText(screen.getByTestId("question-text-q1"), "raise the timeout"));
  await press("question-send-q1");
  expect(sent).toHaveBeenCalledWith("q1", { text: "raise the timeout" });
  expect(cards()).toEqual([]);
});

it("a question without options shows the field at once", async () => {
  const { ask } = await desk();
  await ask("q1");
  expect(screen.getByTestId("question-text-q1")).toBeTruthy();
});

it("says who answered first, and stores no second answer", async () => {
  const { mock, id, ask, sent } = await desk();
  await ask("q1", { options: ["main"] });
  sent.mockImplementationOnce(async () => {
    mock.control.pushBatch([{ kind: "upsert", entity: { type: "question", value: questionRow(id, "q1", { options: ["main"], status: "answered", answered_by: { kind: "user", name: "Ola" }, answer: "next" }) } }]);
    throw new ApiError("refused", "already_answered");
  });
  await act(async () => void fireEvent.press(screen.getByLabelText("Answer main")));
  expect(screen.getByTestId("question-failure-q1")).toHaveTextContent(en["refusal.question.alreadyAnswered"]);
  expect(screen.getByTestId("question-answered-q1")).toHaveTextContent(/Ola.*next/);
  expect(section().queryByTestId("needs-you-count")).toBeNull();
});

it("a question answered elsewhere leaves", async () => {
  const { ask } = await desk();
  await ask("q1");
  await ask("q1", { status: "answered", answered_by: { kind: "coordinator" }, answer: "next" });
  expect(cards()).toEqual([]);
});

it("dismisses a question whose asker stopped", async () => {
  const { ask } = await desk();
  await ask("q1", { status: "asker_gone" });
  expect(section().getByTestId("question-asker-gone-q1")).toBeTruthy();
  await press("question-dismiss-q1");
  expect(cards()).toEqual([]);
});

it("an overdue item leads to the Board", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "task", value: taskRow(id, "late1", { phase: "review_ship", review_overdue: true }) });
  await press("needs-you-board-late1");
  expect(screen.getByTestId("coordinator-board")).toBeTruthy();
});

it("a viewer reads the question and has no control", async () => {
  const { mock, ask } = await desk();
  await ask("q1", { options: ["main"], user_only: true });
  await ask("q2", { status: "asker_gone" });
  await act(async () => mock.control.setRole("viewer"));
  expect(section().getByTestId("question-q1")).toHaveTextContent(/Which base\?/);
  expect(section().queryByLabelText("Answer main")).toBeNull();
  expect(section().queryByTestId("question-own-q1")).toBeNull();
  expect(section().queryByTestId("question-dismiss-q2")).toBeNull();
});

it("offers Withdraw on an overdue approval by the task's value, not the project's", async () => {
  const { mock, id } = await desk();
  const approved = (task: string, value: "required" | "not_required") =>
    ({ type: "task" as const, value: taskRow(id, task, { phase: "review_ship", review_overdue: true, decision: { kind: "approve", at: 1, merging: false }, settings: { approval: { in_force: value, source: { level: "coordinator" }, default: { in_force: value, source: { level: "coordinator" } } } } }) });
  await push(mock, approved("late1", "not_required"));
  expect(screen.queryByTestId("needs-you-withdraw-late1")).toBeNull();
  await act(async () => void (await mock.api.orchestrator.updateProject(PROJECT, { requireApproval: false })));
  await push(mock, approved("late2", "required"));
  expect(screen.getByTestId("needs-you-withdraw-late2")).toBeTruthy();
});
