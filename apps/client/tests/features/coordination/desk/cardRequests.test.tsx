// 3069 M2 review round 2 (R1, R2): an answer in flight and its refusal are the card's, not the mounted component's.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, type ProposalOutcome, type QuestionRow } from "@micold/protocol";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { resetDrafts } from "../../../../src/platform/drafts";
import { preferences } from "../../../../src/platform/preferences";
import { proposalQuestion, proposalRow } from "../../../support/workerTuning";
import { openDesk, press, push, questionRow, run, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ sideHidden: false, wideSideShown: false });
  resetDrafts();
});

async function desk() {
  const { mock, ids } = await withCoordinators("alpha");
  const id = ids.alpha!;
  await openDesk(mock, { id });
  await run(mock, id);
  const answer = jest.spyOn(mock.api.orchestrator, "answerQuestion");
  const propose = () => push(mock, { type: "question", value: proposalQuestion(proposalRow(id, "p1")) });
  const sent = jest.spyOn(mock.api.orchestrator, "answerWorkerProposal");
  return { mock, id, answer, propose, sent };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((ok, no) => {
    resolve = ok;
    reject = no;
  });
  return { promise, resolve, reject };
}

const has = (id: string) => screen.queryByTestId(id) !== null;
const option = () => screen.getByLabelText("Answer main");
const pressOption = () => act(async () => void fireEvent.press(option()));
/** The card is unmounted and mounted again, by the hidden column or by the Board. */
const AWAY = [
  ["the column hidden and shown", ["desk-side-toggle"], ["desk-side-toggle"]],
  ["the Board opened and left", ["coordinator-tab-kanban"], ["coordinator-tab-chat"]],
] as const;
const go = async (steps: readonly string[]) => {
  for (const step of steps) await press(step);
};

it("drops a refusal when a proposal is answered again", async () => {
  const { propose, sent } = await desk();
  await propose();
  sent.mockImplementationOnce(async () => {
    throw new ApiError("timeout");
  });
  await press("proposal-confirm-p1");
  expect(has("question-failure-p1")).toBe(true);
  sent.mockImplementationOnce(() => new Promise(() => {}));
  await press("proposal-confirm-p1");
  expect(has("question-failure-p1")).toBe(false);
});

it("drops a refusal when a dismissal is tried again", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "question", value: questionRow(id, "q1", { status: "asker_gone" }) });
  const dismiss = jest.spyOn(mock.api.orchestrator, "dismissQuestion");
  dismiss.mockImplementationOnce(async () => {
    throw new ApiError("timeout");
  });
  await press("question-dismiss-q1");
  expect(has("question-failure-q1")).toBe(true);
  dismiss.mockImplementationOnce(() => new Promise(() => {}));
  await press("question-dismiss-q1");
  expect(has("question-failure-q1")).toBe(false);
});

it.each(AWAY)("says a refusal that came while the card was gone: %s", async (_name, leave, back) => {
  const { mock, id, answer } = await desk();
  await push(mock, { type: "question", value: questionRow(id, "q1", { options: ["main"] }) });
  const call = deferred<never>();
  answer.mockImplementationOnce(() => call.promise);
  await pressOption();
  await go(leave);
  await act(async () => call.reject(new ApiError("timeout")));
  await go(back);
  expect(screen.getByTestId("question-failure-q1")).toHaveTextContent(en["error.timeout"]);
  expect(option()).toBeEnabled();
});

it.each(AWAY)("takes no second answer while the first is on its way: %s", async (_name, leave, back) => {
  const { mock, id, answer } = await desk();
  await push(mock, { type: "question", value: questionRow(id, "q1", { options: ["main"] }) });
  answer.mockImplementationOnce(() => new Promise(() => {}));
  await pressOption();
  await go(leave);
  await go(back);
  expect(option()).toBeDisabled();
  await pressOption();
  expect(answer).toHaveBeenCalledTimes(1);
});

it.each(AWAY)("lets the card go when an answer is taken while it was gone: %s", async (_name, leave, back) => {
  const { mock, id, answer } = await desk();
  const q = questionRow(id, "q1", { options: ["main"] });
  await push(mock, { type: "question", value: q });
  const call = deferred<QuestionRow>();
  answer.mockImplementationOnce(() => call.promise);
  await pressOption();
  await go(leave);
  const answered: QuestionRow = { ...q, status: "answered", answered_by: { kind: "user", name: "you" }, answer: "main" };
  await push(mock, { type: "question", value: answered });
  await act(async () => call.resolve(answered));
  await go(back);
  expect(has("question-q1")).toBe(false);
});

it.each(AWAY)("lets a proposal's card go when its answer is taken while it was gone: %s", async (_name, leave, back) => {
  const { mock, id, propose, sent } = await desk();
  await propose();
  const call = deferred<{ outcome: ProposalOutcome; question: QuestionRow }>();
  sent.mockImplementationOnce(() => call.promise);
  await press("proposal-confirm-p1");
  await go(leave);
  const closed = proposalQuestion(proposalRow(id, "p1", { state: "confirmed" }), { status: "answered", answered_by: { kind: "user", name: "you" } });
  await push(mock, { type: "question", value: closed });
  await act(async () => call.resolve({ outcome: { outcome: "confirmed" }, question: closed }));
  await go(back);
  expect(has("question-p1")).toBe(false);
});

it.each(AWAY)("says what became of a proposal's answer that came while the card was gone: %s", async (_name, leave, back) => {
  const { id, propose, sent } = await desk();
  await propose();
  const call = deferred<{ outcome: ProposalOutcome; question: QuestionRow }>();
  sent.mockImplementationOnce(() => call.promise);
  await press("proposal-confirm-p1");
  await go(leave);
  await act(async () => call.resolve({ outcome: { outcome: "settling" }, question: proposalQuestion(proposalRow(id, "p1")) }));
  await go(back);
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent(en["proposal.outcome.notTaken"]);
});

it.each(AWAY)("keeps a proposal's buttons off while its answer is on its way: %s", async (_name, leave, back) => {
  const { propose, sent } = await desk();
  await propose();
  sent.mockImplementationOnce(() => new Promise(() => {}));
  await press("proposal-confirm-p1");
  await go(leave);
  await go(back);
  expect(screen.getByTestId("proposal-confirm-p1")).toBeDisabled();
  expect(screen.getByTestId("proposal-decline-p1")).toBeDisabled();
});

it.each(AWAY)("says an answer was not taken when its write came and failed while the card was gone: %s", async (_name, leave, back) => {
  const { id, propose, sent } = await desk();
  await propose();
  const call = deferred<{ outcome: ProposalOutcome; question: QuestionRow }>();
  sent.mockImplementationOnce(() => call.promise);
  await press("proposal-confirm-p1");
  await go(leave);
  // Being stored by the answer, open again by the feed when the card is back.
  await act(async () => call.resolve({ outcome: { outcome: "settling" }, question: proposalQuestion(proposalRow(id, "p1", { state: "applying" })) }));
  await go(back);
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent(en["proposal.outcome.notTaken"]);
});
