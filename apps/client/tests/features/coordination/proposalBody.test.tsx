// #2996 M9 (US3 s6, s8, s9; FR-008 to FR-010, FR-034): a coordinator's proposal in "Needs you", answered in place.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type ProposalOutcome, type QuestionRow, type WorkerProposal } from "@micold/protocol";
import en from "../../../src/i18n/en.json";
import pl from "../../../src/i18n/pl.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { resetDrafts } from "../../../src/platform/drafts";
import { PROJECT, proposalQuestion, proposalRow } from "../../support/workerTuning";
import { openDesk, press, push, run, taskRow, withCoordinators } from "./desk/support";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  resetDrafts();
  localeStore.getState().setLocale("en");
});

async function desk() {
  const { mock, ids } = await withCoordinators("alpha");
  const id = ids.alpha!;
  await openDesk(mock, { id });
  await run(mock, id);
  const propose = (key: string, over: Partial<WorkerProposal> = {}, q: Partial<QuestionRow> = {}) => push(mock, { type: "question", value: proposalQuestion(proposalRow(id, key, over), q) });
  return { mock, id, propose, sent: jest.spyOn(mock.api.orchestrator, "answerWorkerProposal") };
}
const card = (id = "p1") => within(screen.getByTestId(`question-${id}`));
const note = (text: string, id = "p1") => act(async () => void fireEvent.changeText(screen.getByTestId(`proposal-note-${id}`), text));

it("shows the project, setting, values, reason, evidence, coordinator, time and the workers it reaches", async () => {
  const { mock, id, propose } = await desk();
  await push(mock, { type: "task", value: taskRow(id, "t1", { title: "Speed up the linker" }) });
  await propose("p1");
  expect(card().getByText(`Change the memory of the workers of ${PROJECT}?`)).toBeTruthy();
  expect(card().queryByText("server subject")).toBeNull();
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent("4 GiB");
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("8 GiB");
  expect(card().getByTestId("proposal-reason-p1")).toHaveTextContent("The build was killed while linking.");
  expect(card().getByTestId("proposal-evidence-p1")).toHaveTextContent(/Out of memory · 3 times · last .* · limit 4 GiB · task: Speed up the linker.*High memory use · once · last .* · measured 3,891 MiB · limit 4 GiB/);
  expect(card().getByTestId("question-from-p1")).toHaveTextContent("Coordinator alpha");
  expect(card().getByTestId("question-time-p1")).toBeTruthy();
  expect(card().getByTestId("proposal-affects-p1")).toHaveTextContent("2 workers of this project get it with their next pod. 1 of them ran out of memory and starts again for it after its turn.");
  for (const absent of ["proposal-above-p1", "proposal-replaces-p1", "proposal-asked-p1", "question-own-p1"]) expect(card().queryByTestId(absent)).toBeNull();
});

it("says what is above the limit, what it replaces, and that nothing measured supports it", async () => {
  const { propose } = await desk();
  await propose("p1", { above_limit: "8Gi", new_value: "12Gi", replaces_value: "10Gi", user_asked: true, evidence: [], affects: { workers: 0, restarts: 0 } });
  expect(card().getByTestId("proposal-above-p1")).toHaveTextContent(/Above the administrator's limit of 8 GiB\.$/);
  expect(card().getByTestId("proposal-replaces-p1")).toHaveTextContent("It takes the place of an open proposal for 10 GiB.");
  expect(card().getByTestId("proposal-asked-p1")).toHaveTextContent("The coordinator says that you asked for this; no measurement supports it.");
  expect(card().getByTestId("proposal-affects-p1")).toHaveTextContent("No worker runs in this project now. The next one gets it.");
});

it.each([
  [{ setting: "cpu", old_value: "500m", new_value: "2" }, "0.5 CPUs", "2 CPUs"],
  [{ setting: "cpu", old_value: "1", new_value: null }, "1 CPU", "the administrator's default"],
  [{ setting: "model", old_value: null, new_value: "opus" }, "the default of the AI CLI", "Opus"],
  [{ setting: "effort", old_value: "low", new_value: "high" }, "Low", "High"],
  [{ setting: "memory", old_value: "1536Mi", new_value: "5.5Gi" }, "1,536 MiB", "5.5 GiB"],
])("names the values of %j", async (over, old, next) => {
  const { propose } = await desk();
  await propose("p1", over);
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent(old);
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent(next);
});

it("folds a long reason, and opens it in place", async () => {
  const { propose } = await desk();
  await propose("p1", { reason: "word ".repeat(120) });
  const reason = () => card().getByTestId("proposal-reason-p1");
  expect(reason().props.numberOfLines).toBe(4);
  await act(async () => void fireEvent.press(card().getByLabelText("Show the whole reason")));
  expect(reason().props.numberOfLines).toBeUndefined();
});

it("confirms in one press, with no dialog; the card and the count go", async () => {
  const { propose, sent } = await desk();
  await propose("p1");
  expect(card().getByLabelText("Confirm: Memory: 8 GiB")).toHaveTextContent("Confirm");
  await press("proposal-confirm-p1");
  expect(sent).toHaveBeenCalledWith("p1", "confirm", undefined);
  expect(screen.queryByTestId("question-p1")).toBeNull();
  expect(screen.queryByTestId("needs-you-count")).toBeNull();
});

it("declines with the note; a note is no answer and does not go with a confirmation", async () => {
  const { propose, sent } = await desk();
  await propose("p1");
  await note("  Too much  ");
  expect(sent).not.toHaveBeenCalled();
  expect(screen.getByTestId("proposal-confirm-p1")).toBeDisabled();
  expect(screen.getByTestId("proposal-note-p1-note")).toHaveTextContent("Only a decline takes a note. Clear it to confirm.");
  await press("proposal-decline-p1");
  expect(sent).toHaveBeenCalledWith("p1", "decline", "Too much");
  expect(screen.queryByTestId("question-p1")).toBeNull();
});

it("holds back a note over 2,000 characters", async () => {
  const { propose } = await desk();
  await propose("p1");
  await note("x".repeat(2001));
  expect(screen.getByTestId("proposal-decline-p1")).toBeDisabled();
  expect(screen.getByTestId("proposal-note-p1-note")).toHaveTextContent("At most 2,000 characters.");
});

it("shows that an answer is on its way, and takes no second one", async () => {
  const { propose, sent } = await desk();
  await propose("p1");
  let done!: (e: Error) => void;
  sent.mockImplementationOnce(() => new Promise((_, reject) => (done = reject)));
  await press("proposal-confirm-p1");
  expect(screen.getByTestId("proposal-confirm-p1")).toBeDisabled();
  expect(screen.getByTestId("proposal-decline-p1")).toBeDisabled();
  await act(async () => done(new ApiError("timeout")));
  expect(screen.getByTestId("question-failure-p1")).toHaveTextContent(en["error.timeout"]);
  expect(screen.getByTestId("proposal-confirm-p1")).toBeEnabled();
});

it("stays open when the value was not written, and says why", async () => {
  const { mock, propose } = await desk();
  await propose("p1");
  mock.control.failWorkerChanges("the cluster refused it");
  await press("proposal-confirm-p1");
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent("Not stored: the cluster refused it. The proposal stays open; you can try again.");
  expect(screen.getByTestId("proposal-confirm-p1")).toBeEnabled();
});

it("tells of an unclear answer until the proposal is open again, then that it was not taken", async () => {
  const { mock, id, propose, sent } = await desk();
  await propose("p1");
  const applying = proposalQuestion(proposalRow(id, "p1", { state: "applying" }));
  sent.mockImplementationOnce(async () => ({ outcome: { outcome: "settling" }, question: applying }));
  await press("proposal-confirm-p1");
  const said = () => screen.getByTestId("proposal-outcome-p1");
  expect(said()).toHaveTextContent(en["proposal.outcome.settling"]);
  await push(mock, { type: "question", value: applying });
  expect(said()).toHaveTextContent(en["proposal.outcome.settling"]);
  expect(screen.queryByTestId("proposal-confirm-p1")).toBeNull();
  await propose("p1");
  expect(said()).toHaveTextContent("Your answer was not taken and nothing was stored. The proposal is still open; you can answer again.");
  await act(async () => localeStore.getState().setLocale("pl"));
  expect(said()).toHaveTextContent(pl["proposal.outcome.notTaken"]);
  mock.control.failWorkerChanges("the cluster refused it");
  await press("proposal-confirm-p1");
  expect(said()).toHaveTextContent(/^Nie zapisano: /);
});

it("says the answer was not taken when the proposal it names is still open", async () => {
  const { id, propose, sent } = await desk();
  await propose("p1");
  // Another write of the setting is under way: this answer changed nothing and no `applying` follows.
  sent.mockImplementationOnce(async () => ({ outcome: { outcome: "settling" }, question: proposalQuestion(proposalRow(id, "p1")) }));
  await press("proposal-confirm-p1");
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent(en["proposal.outcome.notTaken"]);
  expect(screen.getByTestId("proposal-confirm-p1")).toBeEnabled();
});

it("tells the same when the feed was open again before the answer came", async () => {
  const { id, propose, sent } = await desk();
  await propose("p1");
  const applying = proposalQuestion(proposalRow(id, "p1", { state: "applying" }));
  let done!: () => void;
  sent.mockImplementationOnce(() => new Promise((resolve) => (done = () => resolve({ outcome: { outcome: "settling" }, question: applying }))));
  await press("proposal-confirm-p1");
  await propose("p1", { state: "applying" });
  await propose("p1");
  await act(async () => done());
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent(en["proposal.outcome.notTaken"]);
});

it.each<["confirm" | "decline", "confirmed" | "declined", string]>([
  ["confirm", "confirmed", "Confirmed by you."],
  ["decline", "declined", "Declined by you. Nothing was changed."],
])("has no buttons once a %s was taken, before the feed says so", async (press_, state, said) => {
  const { id, propose, sent } = await desk();
  await propose("p1");
  sent.mockImplementationOnce(async () => ({ outcome: { outcome: state }, question: proposalQuestion(proposalRow(id, "p1", { state }), { status: "answered", answered_by: { kind: "user", name: "you" } }) }));
  await press(`proposal-${press_}-p1`);
  for (const absent of ["proposal-confirm-p1", "proposal-decline-p1", "proposal-note-p1"]) expect(screen.queryByTestId(absent)).toBeNull();
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent(said);
});

const LATE: [string, ProposalOutcome, Partial<WorkerProposal>, Partial<QuestionRow>, string][] = [
  ["replaced", { outcome: "replaced", by_proposal: "p2" }, { state: "replaced" }, { status: "dismissed" }, "A newer proposal took its place. Nothing was changed."],
  ["outdated", { outcome: "outdated", why: "the value is 5Gi now" }, { state: "outdated", note: "the value is 5Gi now" }, { status: "dismissed" }, "It no longer holds: the value is 5Gi now. Nothing was changed."],
  ["withdrawn", { outcome: "withdrawn" }, { state: "withdrawn" }, { status: "dismissed" }, "The coordinator took it back. Nothing was changed."],
  ["already confirmed", { outcome: "already_answered", by: "Ola", answer: "confirmed" }, { state: "confirmed" }, { status: "answered", answered_by: { kind: "user", name: "Ola" }, answer: "Confirm" }, "Confirmed by Ola."],
  ["already declined", { outcome: "already_answered", by: "Ola", answer: "declined" }, { state: "declined" }, { status: "answered", answered_by: { kind: "user", name: "Ola" }, answer: "Decline" }, "Declined by Ola. Nothing was changed."],
];
it.each(LATE)("tells a late answer that it was %s, without buttons, until it is hidden", async (_, outcome, over, q, said) => {
  const { mock, id, propose, sent } = await desk();
  await propose("p1");
  sent.mockImplementationOnce(async () => {
    const question = proposalQuestion(proposalRow(id, "p1", over), q);
    mock.control.pushBatch([
      { kind: "upsert", entity: { type: "question", value: question } },
      { kind: "upsert", entity: { type: "question", value: proposalQuestion(proposalRow(id, "p2", { new_value: "12Gi" })) } },
    ]);
    return { outcome, question };
  });
  await press("proposal-confirm-p1");
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent(said);
  expect(screen.queryByTestId("proposal-confirm-p1")).toBeNull();
  expect(screen.queryByTestId("proposal-note-p1")).toBeNull();
  expect(card("p2").getByTestId("proposal-new-p2")).toHaveTextContent("12 GiB");
  expect(screen.getByTestId("needs-you-count")).toHaveTextContent("1");
  await press("question-seen-p1");
  expect(screen.queryByTestId("question-p1")).toBeNull();
});

it("keeps a closed proposal that has left the feed, from the answer", async () => {
  const { mock, id, propose, sent } = await desk();
  await propose("p1");
  sent.mockImplementationOnce(async () => {
    mock.control.pushChange({ kind: "remove", entity: { type: "question", id: "p1" } });
    return { outcome: { outcome: "withdrawn" }, question: proposalQuestion(proposalRow(id, "p1", { state: "withdrawn" }), { status: "dismissed" }) };
  });
  await press("proposal-confirm-p1");
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent("The coordinator took it back. Nothing was changed.");
});

it("shows a proposal that is being stored without buttons", async () => {
  const { propose } = await desk();
  await propose("p1", { state: "applying" });
  expect(screen.getByTestId("proposal-outcome-p1")).toHaveTextContent("It is being stored. This card shows the result.");
  expect(screen.queryByTestId("proposal-confirm-p1")).toBeNull();
});

it("a viewer reads it and has no buttons", async () => {
  const { mock, propose } = await desk();
  await propose("p1");
  await act(async () => mock.control.setRole("viewer"));
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("8 GiB");
  for (const absent of ["proposal-confirm-p1", "proposal-decline-p1", "proposal-note-p1"]) expect(screen.queryByTestId(absent)).toBeNull();
});

it("is in Polish, the buttons too", async () => {
  localeStore.getState().setLocale("pl");
  const { propose } = await desk();
  await propose("p1", { affects: { workers: 5, restarts: 2 } });
  expect(screen.getByTestId("proposal-confirm-p1")).toHaveTextContent(pl["proposal.confirm"]);
  expect(screen.getByTestId("proposal-decline-p1")).toHaveTextContent(pl["proposal.decline"]);
  expect(screen.getByTestId("proposal-affects-p1")).toHaveTextContent(/^5 pracowników tego projektu .* 2 pracownicy, którym zabrakło pamięci, uruchomią się /);
});
