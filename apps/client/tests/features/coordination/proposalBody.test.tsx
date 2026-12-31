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
  expect(card().getByText(`Change the memory limit of the workers of ${PROJECT}?`)).toBeTruthy();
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
  expect(card().getByTestId("proposal-affects-p1")).toHaveTextContent("No worker runs in this project now. The next one gets it. A worker that ran out of memory starts again when its limit is raised.");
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

const lines = (n: number, of = "echo") => Array.from({ length: n }, (_, i) => `${of} ${i + 1}\n`).join("");
const diffOf = (n: number): WorkerProposal["diff"] => ({
  kind: "text",
  hunks: [{ old_start: 1, old_len: 1, new_start: 1, new_len: n, section: "", old_no_newline: false, new_no_newline: false, lines: [{ kind: "removed", text: "echo 0", old: 1 }, ...Array.from({ length: n }, (_, i) => ({ kind: "added" as const, text: `echo ${i + 1}`, new: i + 1 }))] }],
});
const fold = (label: string | RegExp) => card().getByLabelText(label);

it("shows a short text whole and as a difference", async () => {
  const { propose } = await desk();
  await propose("p1", { setting: "startup_script", old_value: "echo 0\n", new_value: lines(2), diff: diffOf(2) });
  expect(card().getByText(`Change the start-up script of the workers of ${PROJECT}?`)).toBeTruthy();
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent("1 line");
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("2 lines");
  expect(within(card().getByTestId("proposal-diff-p1")).getByText("- echo 0")).toBeTruthy();
  expect(within(card().getByTestId("proposal-diff-p1")).getByText("+ echo 2")).toBeTruthy();
  expect(card().getByTestId("proposal-text-p1")).toHaveTextContent(/echo 1.echo 2/s);
  expect(card().getByLabelText("Confirm: Start-up script: 2 lines")).toBeTruthy();
  expect(card().getByTestId("proposal-affects-p1")).toHaveTextContent(/get it with their next pod/);
});

it("folds a long text and its difference, says how long it is, and opens each in place", async () => {
  const { propose } = await desk();
  await propose("p1", { setting: "skill:tests", old_value: "echo 0\n", new_value: lines(40), diff: diffOf(40) });
  expect(card().getByText(`Change the skill tests of the workers of ${PROJECT}?`)).toBeTruthy();
  for (const absent of ["proposal-diff-p1", "proposal-text-p1"]) expect(card().queryByTestId(absent)).toBeNull();
  expect(fold("The change")).toBeCollapsed();
  await act(async () => void fireEvent.press(fold("The change")));
  expect(fold("The change")).toBeExpanded();
  expect(card().getByTestId("proposal-diff-p1")).toHaveTextContent(/@@ -1,1 \+1,40 @@/);
  await act(async () => void fireEvent.press(fold("The whole new text (40 lines)")));
  expect(card().getByTestId("proposal-text-p1")).toHaveTextContent(/echo 40/);
});

it("folds one line that is very long", async () => {
  const { propose } = await desk();
  await propose("p1", { setting: "instructions", old_value: null, new_value: "word ".repeat(400), diff: diffOf(1) });
  expect(card().queryByTestId("proposal-text-p1")).toBeNull();
  expect(fold("The whole new text (1 line)")).toBeTruthy();
});

it("shows a new text once, and of a removed one what goes", async () => {
  const { propose } = await desk();
  await propose("p1", { setting: "hook:fmt", old_value: null, new_value: "{}\n", diff: diffOf(1) });
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent("none");
  expect(card().getByTestId("proposal-text-p1")).toHaveTextContent("{}");
  expect(card().queryByTestId("proposal-diff-p1")).toBeNull();
  await propose("p1", { setting: "hook:fmt", old_value: "{}\n", new_value: null, diff: diffOf(1) });
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("none");
  expect(fold("The text that is removed (1 line)")).toBeTruthy();
  expect(card().getByTestId("proposal-text-p1")).toHaveTextContent("{}");
});

it("shows a variable by its value, and a long one whole below", async () => {
  const { propose } = await desk();
  await propose("p1", { setting: "env:CARGO_HOME", old_value: null, new_value: "/cache/cargo", replaces_value: "default" });
  expect(card().getByText(`Change the variable CARGO_HOME of the workers of ${PROJECT}?`)).toBeTruthy();
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("/cache/cargo");
  expect(card().queryByTestId("proposal-text-p1")).toBeNull();
  await propose("p1", { setting: "env:LIST", old_value: null, new_value: "abc,".repeat(50) });
  expect(card().getByTestId("proposal-text-p1")).toHaveTextContent("abc,".repeat(50));
});

it("shows the whole of a long value that a short one or none takes the place of", async () => {
  const { propose } = await desk();
  const old = `${"abc,".repeat(300)}the end`;
  await propose("p1", { setting: "env:LIST", old_value: old, new_value: "abc" });
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("abc");
  expect(card().queryByTestId("proposal-text-p1")).toBeNull();
  expect(card().queryByTestId("proposal-old-text-p1")).toBeNull();
  await act(async () => void fireEvent.press(fold("The whole text of now (1 line)")));
  expect(card().getByTestId("proposal-old-text-p1")).toHaveTextContent(old);
  await propose("p1", { setting: "env:LIST", old_value: "a\nb", new_value: "x\ny" });
  expect(card().getByTestId("proposal-old-text-p1")).toHaveTextContent(/a.b/s);
  expect(card().getByTestId("proposal-text-p1")).toHaveTextContent(/x.y/s);
});

it("shows the text of now too when there is no difference to show", async () => {
  const { propose } = await desk();
  for (const diff of [undefined, { kind: "too_large", added: 1, removed: 1 } as WorkerProposal["diff"]]) {
    await propose("p1", { setting: "startup_script", old_value: "echo 0\n", new_value: "echo 1\n", diff });
    expect(card().getByTestId("proposal-old-text-p1")).toHaveTextContent("echo 0");
    expect(card().getByTestId("proposal-text-p1")).toHaveTextContent("echo 1");
  }
  await propose("p1", { setting: "startup_script", old_value: "echo 0\n", new_value: lines(2), diff: diffOf(2) });
  expect(card().queryByTestId("proposal-old-text-p1")).toBeNull();
});

it("makes a character that shows nothing or turns the text visible, in the text, the difference and a value", async () => {
  const { propose } = await desk();
  const hidden = "run \u202Etxt.sh\u202C\u200B\r";
  const diff = diffOf(1);
  if (diff?.kind === "text") diff.hunks[0]!.lines[1] = { kind: "added", text: hidden, new: 1 };
  await propose("p1", { setting: "startup_script", old_value: "echo 0\n", new_value: `${hidden}\n\tend\n`, diff });
  const seen = "run [U+202E]txt.sh[U+202C][U+200B][U+000D]";
  expect(card().getByText(`${seen}\n\tend\n`)).toBeTruthy();
  expect(within(card().getByTestId("proposal-diff-p1")).getByText(`+ ${seen}`)).toBeTruthy();
  await propose("p1", { setting: "env:MODE", old_value: null, new_value: "a\u2066b" });
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("a[U+2066]b");
});

it("tells an empty value from none, and a value `default` from a removal", async () => {
  const { propose } = await desk();
  await propose("p1", { setting: "env:MODE", old_value: "", new_value: null, replaces_value: "" });
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent("empty");
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("none");
  expect(card().getByTestId("proposal-replaces-p1")).toHaveTextContent("It takes the place of an open proposal for empty.");
  await propose("p1", { setting: "env:MODE", old_value: null, new_value: "a", replaces_value: "default" });
  expect(card().getByTestId("proposal-replaces-p1")).toHaveTextContent("It takes the place of an open proposal for default.");
  await propose("p1", { setting: "env:MODE", old_value: null, new_value: "a", replaces_value: "default", replaces_removal: true });
  expect(card().getByTestId("proposal-replaces-p1")).toHaveTextContent("It takes the place of an open proposal for none.");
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
  expect(card().getByLabelText("Confirm: Memory limit: 8 GiB")).toHaveTextContent("Confirm");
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

// #3110 FR-012: both memory values of the next worker's pod.
const pod = (limit: string, request = limit, follows = limit === request) => ({ limit, request, follows });
it.each<[string, Partial<WorkerProposal>, { old: string; next: string; limit: string; request: string; confirm: string }]>([
  ["a limit that the request follows", { new_value: "10Gi", memory: { now: pod("6Gi"), next: pod("10Gi") } }, { old: "6 GiB", next: "10 GiB", limit: "10 GiB", request: "10 GiB, the same as the limit", confirm: "Memory limit: 10 GiB" }],
  ["a limit beside a request that stays", { new_value: "10Gi", memory: { now: pod("6Gi", "2Gi"), next: pod("10Gi", "2Gi") } }, { old: "6 GiB", next: "10 GiB", limit: "10 GiB", request: "2 GiB", confirm: "Memory limit: 10 GiB" }],
  ["a request below the limit", { setting: "memory_request", new_value: "2Gi", memory: { now: pod("10Gi"), next: pod("10Gi", "2Gi") } }, { old: "10 GiB, the same as the limit", next: "2 GiB", limit: "10 GiB", request: "2 GiB", confirm: "Memory request: 2 GiB" }],
  ["a request that goes back to the limit", { setting: "memory_request", old_value: "2Gi", new_value: null, memory: { now: pod("6Gi", "2Gi"), next: pod("6Gi") } }, { old: "2 GiB", next: "the same as the limit, 6 GiB", limit: "6 GiB", request: "6 GiB, the same as the limit", confirm: "Memory request: the same as the limit, 6 GiB" }],
  ["a request that goes back to the template's", { setting: "memory_request", old_value: "2Gi", new_value: null, memory: { now: pod("6Gi", "2Gi"), next: pod("6Gi", "3Gi") } }, { old: "2 GiB", next: "the administrator's default, 3 GiB", limit: "6 GiB", request: "3 GiB", confirm: "Memory request: the administrator's default, 3 GiB" }],
  ["a limit that goes back to the template's", { new_value: null, memory: { now: pod("10Gi", "2Gi"), next: pod("6Gi", "2Gi") } }, { old: "10 GiB", next: "the administrator's default, 6 GiB", limit: "6 GiB", request: "2 GiB", confirm: "Memory limit: the administrator's default, 6 GiB" }],
])("shows both memory values that the next worker's pod has after %s", async (_, over, said) => {
  const { propose } = await desk();
  await propose("p1", over);
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent(said.old);
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent(said.next);
  expect(card().getByText("The next worker's pod")).toBeTruthy();
  expect(card().getByTestId("proposal-next-limit-p1")).toHaveTextContent(said.limit);
  expect(card().getByTestId("proposal-next-request-p1")).toHaveTextContent(said.request);
  expect(card().getByLabelText(`Confirm: ${said.confirm}`)).toBeTruthy();
});

it("says what restarts: a killed worker for a larger limit, none for a request", async () => {
  const { propose } = await desk();
  await propose("p1", { affects: { workers: 2, restarts: 0 } });
  expect(card().getByTestId("proposal-affects-p1")).toHaveTextContent("2 workers of this project get it with their next pod. A worker that ran out of memory starts again when its limit is raised.");
  await propose("p1", { setting: "memory_request", new_value: "2Gi", affects: { workers: 1, restarts: 0 } });
  expect(card().getByText(`Change the memory request of the workers of ${PROJECT}?`)).toBeTruthy();
  expect(card().getByTestId("proposal-affects-p1")).toHaveTextContent("1 worker of this project gets it with its next pod. No worker is started again for it.");
  await propose("p1", { setting: "cpu", old_value: "1", new_value: "2", affects: { workers: 1, restarts: 0 } });
  expect(card().getByTestId("proposal-affects-p1")).toHaveTextContent("1 worker of this project gets it with its next pod.");
});

it("has no values of a next pod for another setting, before the cluster was read, or once it is over", async () => {
  const { propose } = await desk();
  const none = () => expect(card().queryByText("The next worker's pod")).toBeNull();
  await propose("p1");
  none();
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent("4 GiB");
  await propose("p1", { setting: "memory_request", new_value: null });
  none();
  expect(card().getByTestId("proposal-new-p1")).toHaveTextContent("none of its own");
  await propose("p1", { state: "applying", new_value: "8Gi", memory: { now: pod("6Gi"), next: pod("8Gi") } });
  none();
});

it("a viewer reads both values, in Polish too, and has no buttons", async () => {
  localeStore.getState().setLocale("pl");
  const { mock, propose } = await desk();
  await propose("p1", { setting: "memory_request", new_value: "2Gi", memory: { now: pod("6Gi"), next: pod("6Gi", "2Gi") } });
  await act(async () => mock.control.setRole("viewer"));
  expect(card().getByText(pl["proposal.next"])).toBeTruthy();
  expect(card().getByTestId("proposal-old-p1")).toHaveTextContent("6 GiB, tyle samo co limit");
  expect(card().getByTestId("proposal-next-request-p1")).toHaveTextContent("2 GiB");
  for (const absent of ["proposal-confirm-p1", "proposal-decline-p1", "proposal-note-p1"]) expect(screen.queryByTestId(absent)).toBeNull();
});

// #3079 US3 (FR-018, FR-022): whether the cluster has room for a larger size.
const HOLDS = "No room in the cluster for it now. This holds for now.";
const RESTARTS = "A worker that starts again for it would wait for room, and can go on at its last size.";
const NO_ROOM = `${HOLDS} You can still confirm. ${RESTARTS}`;
it.each([
  ["room", "There is room in the cluster for it, for now. Nothing is reserved."],
  ["unknown", "Not known for now whether the cluster has room for it."],
] as const)("says with a muted mark that the answer about room is %s, and takes either answer", async (answer, said) => {
  const { mock, propose } = await desk();
  mock.control.setProposalRoom("p1", answer);
  await propose("p1");
  expect(card().getByTestId("proposal-room-p1")).toHaveTextContent(said, { exact: false });
  expect(card().queryByRole("alert")).toBeNull();
  expect(screen.getByTestId("proposal-confirm-p1")).toBeEnabled();
  expect(screen.getByTestId("proposal-decline-p1")).toBeEnabled();
});

it("warns that there is no room for now, and that it can still be confirmed", async () => {
  const { mock, propose, sent } = await desk();
  mock.control.setProposalRoom("p1", "no_room");
  await propose("p1", { setting: "cpu", old_value: "1", new_value: "2" });
  expect(card().getByTestId("proposal-room-p1")).toHaveTextContent(NO_ROOM, { exact: false });
  expect(screen.getByTestId("proposal-decline-p1")).toBeEnabled();
  await press("proposal-confirm-p1");
  expect(sent).toHaveBeenCalledWith("p1", "confirm", undefined);
});

it("asks about room for a larger memory request too", async () => {
  const { mock, propose } = await desk();
  mock.control.setProposalRoom("p1", "no_room");
  await propose("p1", { setting: "memory_request", old_value: "2Gi", new_value: "4Gi" });
  expect(card().getByTestId("proposal-room-p1")).toHaveTextContent(NO_ROOM, { exact: false });
});

it("says of no room only that a worker would wait, when none starts again for the proposal", async () => {
  const { mock, propose } = await desk();
  mock.control.setProposalRoom("p1", "no_room");
  await propose("p1", { affects: { workers: 2, restarts: 0 } });
  expect(card().getByTestId("proposal-room-p1")).toHaveTextContent(`${HOLDS} You can still confirm. A worker would wait for room.`, { exact: false });
  expect(card().getByTestId("proposal-room-p1")).not.toHaveTextContent("last size", { exact: false });
});

it("does not tell a viewer of no room that it can be confirmed", async () => {
  const { mock, propose } = await desk();
  mock.control.setProposalRoom("p1", "no_room");
  await propose("p1");
  await act(async () => mock.control.setRole("viewer"));
  expect(card().getByTestId("proposal-room-p1")).toHaveTextContent(`${HOLDS} ${RESTARTS}`, { exact: false });
  expect(card().getByTestId("proposal-room-p1")).not.toHaveTextContent("confirm", { exact: false });
});

it("shows that it is asking about room, and takes either answer meanwhile", async () => {
  const { mock, propose } = await desk();
  jest.spyOn(mock.api.orchestrator, "proposalRoom").mockImplementation(() => new Promise(() => {}));
  await propose("p1");
  expect(card().getByLabelText("Loading Room in the cluster…")).toBeTruthy();
  expect(screen.getByTestId("proposal-confirm-p1")).toBeEnabled();
  expect(screen.getByTestId("proposal-decline-p1")).toBeEnabled();
});

it("says that room could not be asked about, and asks again on retry", async () => {
  const { mock, propose } = await desk();
  mock.control.setProposalRoom("p1", "unavailable");
  await propose("p1");
  expect(card().getByTestId("proposal-room-p1-failed")).toHaveTextContent(/Room in the cluster unavailable: /);
  expect(screen.getByTestId("proposal-confirm-p1")).toBeEnabled();
  expect(screen.getByTestId("proposal-decline-p1")).toBeEnabled();
  mock.control.setProposalRoom("p1", "no_room");
  await act(async () => void fireEvent.press(card().getByLabelText("Retry loading Room in the cluster")));
  expect(card().getByTestId("proposal-room-p1")).toHaveTextContent(NO_ROOM, { exact: false });
  expect(card().queryByTestId("proposal-room-p1-failed")).toBeNull();
});

it("asks about room when the card shows and every 60 s", async () => {
  const { mock, propose } = await desk();
  const asked = jest.spyOn(mock.api.orchestrator, "proposalRoom");
  jest.useFakeTimers();
  try {
    await propose("p1");
    expect(asked.mock.calls).toEqual([["p1"]]);
    mock.control.setProposalRoom("p1", "no_room");
    await act(async () => void (await jest.advanceTimersByTimeAsync(59_000)));
    expect(asked).toHaveBeenCalledTimes(1);
    await act(async () => void (await jest.advanceTimersByTimeAsync(1_000)));
    expect(asked).toHaveBeenCalledTimes(2);
    expect(card().getByTestId("proposal-room-p1")).toHaveTextContent(NO_ROOM, { exact: false });
    await propose("p1", { state: "applying" });
    await act(async () => void (await jest.advanceTimersByTimeAsync(120_000)));
    expect(asked).toHaveBeenCalledTimes(2);
    expect(card().queryByTestId("proposal-room-p1")).toBeNull();
  } finally {
    jest.useRealTimers();
  }
});

it("says nothing about room for a size that is not larger, or for another proposal", async () => {
  const { mock, propose } = await desk();
  const asked = jest.spyOn(mock.api.orchestrator, "proposalRoom");
  await propose("p1", { setting: "model", old_value: null, new_value: "opus" });
  expect(asked).not.toHaveBeenCalled();
  mock.control.setProposalRoom("p2", "not_a_larger_size");
  await propose("p2", { new_value: "2Gi" });
  expect(asked.mock.calls).toEqual([["p2"]]);
  for (const id of ["p1", "p2"]) for (const absent of [`proposal-room-${id}`, `proposal-room-${id}-loading-live`, `proposal-room-${id}-failed`]) expect(screen.queryByTestId(absent)).toBeNull();
});

it("says the answer about room in Polish", async () => {
  localeStore.getState().setLocale("pl");
  const { mock, propose } = await desk();
  mock.control.setProposalRoom("p1", "no_room");
  await propose("p1");
  expect(card().getByTestId("proposal-room-p1")).toHaveTextContent([pl["proposal.room.noRoom"], pl["proposal.room.confirm"], pl["proposal.room.restarts"]].join(" "), { exact: false });
});
