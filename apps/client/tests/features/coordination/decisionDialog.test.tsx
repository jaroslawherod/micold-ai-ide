// #2814 US4 (T047): the approval gate in the web client, from the mock's feed: who may decide what, the
// commits shown are the commits sent, notes, refusals in words, the states of a merge, what is overdue.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import type { PrRow, TaskRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Desk } from "../../../src/features/coordination/desk/Desk";
import { loadPage } from "../../support/mockRouter";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { openTaskMenu, pressThroughMenu } from "../../support/taskMenu";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1280, height: 900, scale: 1, fontScale: 1 }) }));

const PROJECT = "remote:github.com/acme-org/app";
const HEAD = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
const NEXT = "ffeeddccbbaa00112233445566778899aabbccdd";

async function mounted() {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
  const { id: second } = await mock.api.orchestrator.createCoordinator("search", [PROJECT]);
  // The board is the Kanban tab: open there (the tab is kept per coordinator, #2890).
  window.localStorage.setItem(coordinatorTabKey(id), "kanban");
  loadPage({ id }, "/coordinator");
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const item = (tid: string, over: Partial<TaskRow> = {}): TaskRow => ({
    id: tid, coordinator: id, title: `Task ${tid}`, project: PROJECT, phase: "review_ship", phase_since: 1_700_000_000, holds_slot: true, position: 0, unit: `u-${tid}`, waiting: { cause: "decision" }, ...over,
  });
  const push = (...tasks: TaskRow[]) => act(async () => mock.control.pushBatch(tasks.map((value) => ({ kind: "upsert" as const, entity: { type: "task" as const, value } }))));
  const pr = (tid: string, over: Partial<PrRow> = {}) =>
    act(async () => mock.control.pushBatch([{ kind: "upsert", entity: { type: "pr", value: { key: `${PROJECT}/app#9`, coordinator: id, project: PROJECT, repository: "app", number: 9, state: "open", ci: "passing", review: "none", units: [`u-${tid}`], head: HEAD.slice(0, 7), head_full: HEAD, ...over } } }]));
  const press = pressThroughMenu;
  const older = (tid: string, over: Partial<PrRow> = {}) => pr(tid, { key: `${PROJECT}/app#5`, number: 5, head_full: NEXT, ...over });
  const note = (text: string) => act(async () => void fireEvent.changeText(screen.getByTestId("decision-note"), text));
  const decide = jest.spyOn(mock.api.orchestrator, "decideTask");
  const stored = async (tid: string) => (await mock.api.orchestrator.getSnapshot()).tasks!.find((t) => t.id === tid)!;
  return { mock, id, second, item, push, pr, older, press, note, decide, stored };
}

beforeEach(() => localeStore.getState().setLocale("en"));

describe("deciding about an item (#2814 US4, FR-041)", () => {
  it("sends the commits it shows with the owner's approval, and says who approved", async () => {
    const { item, push, pr, press, decide } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-approve-a");
    expect(within(screen.getByTestId("decision-dialog")).getByText("Approve Task a")).toBeTruthy();
    expect(screen.getByTestId("decision-head-app-9")).toHaveTextContent(new RegExp(HEAD.slice(0, 12)));
    expect(screen.queryByTestId("decision-note")).toBeNull();
    await press("decision-submit");
    expect(decide).toHaveBeenCalledWith("a", "approve", [{ repository: "app", number: 9, head: HEAD }], undefined);
    expect(screen.queryByTestId("decision-dialog")).toBeNull();
    expect(screen.getByTestId("task-decision-a")).toHaveTextContent(/Approved by you$/);
    await openTaskMenu("a");
    for (const action of ["approve", "changes", "reject"]) expect(screen.queryByTestId(`task-${action}-a`)).toBeNull();
  });

  it("takes the owner's approval back while the item waits, and offers it to nobody else (#3158)", async () => {
    const { mock, item, push, pr, press, stored } = await mounted();
    await push(item("a", { decision: { kind: "approve", by: "you", at: 7, merging: false }, waiting: { cause: "checks" } }));
    await pr("a");
    await openTaskMenu("a");
    expect(screen.getByTestId("task-withdraw-a")).toBeTruthy();
    await press("task-withdraw-a");
    expect((await stored("a")).decision).toBeUndefined();
    expect(screen.queryByTestId("task-decision-a")).toBeNull();

    await push(item("a", { decision: { kind: "approve", by: "you", at: 7, merging: true } }));
    await openTaskMenu("a");
    expect(screen.queryByTestId("task-withdraw-a")).toBeNull();

    await act(async () => mock.control.setRole("operator"));
    await push(item("b", { decision: { kind: "approve", by: "you", at: 7, merging: false } }));
    await openTaskMenu("b");
    expect(screen.queryByTestId("task-withdraw-b")).toBeNull();
  });

  it("withdraws from Needs you too, and says why it cannot (#3158)", async () => {
    const { mock, item, push, pr, stored } = await mounted();
    const approved = item("a", { review_overdue: true, decision: { kind: "approve", by: "you", at: 7, merging: false }, waiting: { cause: "checks" } });
    await push(approved);
    await pr("a");
    // Needs you is beside the chat.
    await act(async () => void fireEvent.press(screen.getByTestId("coordinator-tab-chat")));
    jest.spyOn(mock.api.orchestrator, "withdrawApproval").mockRejectedValueOnce(new ApiError("refused", "merge_under_way"));
    await act(async () => void fireEvent.press(screen.getByTestId("needs-you-withdraw-a")));
    expect(screen.getByTestId("needs-you-failure-a")).toHaveTextContent("The merge was sent to GitHub already. The approval cannot be withdrawn.");
    await act(async () => void fireEvent.press(screen.getByTestId("needs-you-withdraw-a")));
    expect((await stored("a")).decision).toBeUndefined();
    expect(screen.queryByTestId("needs-you-withdraw-a")).toBeNull();
  });

  it("does not send commits that nobody looked at: a new one stops it until it is shown", async () => {
    const { item, push, pr, press, decide } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-approve-a");
    await pr("a", { head_full: NEXT });
    expect(screen.getByTestId("decision-head-app-9")).toHaveTextContent(new RegExp(HEAD.slice(0, 12)));
    expect(screen.getByTestId("decision-stale")).toHaveTextContent("The pull requests changed since they were shown. Look at them again.");
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
    await press("decision-refresh");
    expect(screen.getByTestId("decision-head-app-9")).toHaveTextContent(new RegExp(NEXT.slice(0, 12)));
    await press("decision-submit");
    expect(decide).toHaveBeenCalledWith("a", "approve", [{ repository: "app", number: 9, head: NEXT }], undefined);
  });

  it("asks for changes with a note only, of at most 16 KiB", async () => {
    const { item, push, pr, press, note, decide, stored } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-changes-a");
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
    await note("   ");
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
    // Counted in bytes: ł is two.
    await note("ł".repeat(8 * 1024 + 1));
    expect(screen.getByTestId("decision-note-hint")).toHaveTextContent("The note is longer than 16 KiB.");
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
    await note(" Rename the flag. ");
    await press("decision-submit");
    expect(decide).toHaveBeenCalledWith("a", "request_changes", [{ repository: "app", number: 9, head: HEAD }], "Rename the flag.");
    expect((await stored("a")).phase).toBe("implement");
    expect(screen.getByTestId("task-decision-a")).toHaveTextContent(/you asked for changes$/);
  });

  it.each([
    ["reject_close", "rejected"],
    ["reject_todo", "todo"],
  ] as const)("rejects with a note and the choice %s", async (choice, phase) => {
    const { item, push, pr, press, note, decide, stored } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-reject-a");
    await press(`decision-end-${choice}`);
    await note("Not now");
    await press("decision-submit");
    expect(decide).toHaveBeenCalledWith("a", choice, [{ repository: "app", number: 9, head: HEAD }], "Not now");
    expect((await stored("a")).phase).toBe(phase);
  });

  it("says a refusal in words and keeps the note", async () => {
    const { item, push, pr, press, note, decide } = await mounted();
    await push(item("a"));
    await pr("a");
    decide.mockRejectedValueOnce(new ApiError("refused", "already_decided"));
    await press("task-changes-a");
    await note("Why?");
    await press("decision-submit");
    expect(screen.getByTestId("decision-failure")).toHaveTextContent("Somebody decided about this item first.");
    expect(screen.getByTestId("decision-note").props.value).toBe("Why?");
  });

  it("names who decided first while the dialog is open, and keeps the note to copy", async () => {
    const { item, push, pr, press, note } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-changes-a");
    await note("Why?");
    await push(item("a", { phase: "implement", waiting: null, decision: { kind: "changes", by: "Ann", at: 7, merging: false } }));
    expect(screen.getByTestId("decision-gone")).toHaveTextContent(/The item is not in REVIEW\/SHIP any more.*Ann asked for changes/);
    expect(screen.getByTestId("decision-note").props.value).toBe("Why?");
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
  });

  it("offers an operator everything but the approval, with the reason, and a viewer nothing", async () => {
    const { mock, item, push, pr, press } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-approve-a");
    await act(async () => mock.control.setRole("operator"));
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
    await press("decision-cancel");
    await openTaskMenu("a");
    expect(screen.getByTestId("task-approve-a")).toBeDisabled();
    expect(screen.getByTestId("task-approve-why-a")).toHaveTextContent("Only an owner can approve.");
    expect(screen.getByTestId("task-changes-a")).not.toBeDisabled();
    await press("task-reject-a");
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("decision-dialog")).toBeNull();
    await openTaskMenu("a");
    for (const action of ["approve", "changes", "reject"]) expect(screen.queryByTestId(`task-${action}-a`)).toBeNull();
    // The fake backend refuses it as the orchestrator does.
    await act(async () => mock.control.setRole("operator"));
    await expect(mock.api.orchestrator.decideTask("a", "approve", [{ repository: "app", number: 9, head: HEAD }])).rejects.toMatchObject({ code: "forbidden" });
  });

  it("has nothing to approve without an open pull request, and still sends back or rejects", async () => {
    const { item, push, pr } = await mounted();
    await push(item("a"));
    await pr("a", { state: "closed" });
    await openTaskMenu("a");
    expect(screen.getByTestId("task-approve-a")).toBeDisabled();
    expect(screen.getByTestId("task-approve-why-a")).toHaveTextContent("There is no open pull request to approve.");
    await pr("a", { head_full: null });
    expect(screen.getByTestId("task-approve-why-a")).toHaveTextContent("The commits of its pull request were not read yet.");
    expect(screen.getByTestId("task-reject-a")).not.toBeDisabled();
  });

  it("is about the latest pull request of a repository only, as the orchestrator is", async () => {
    const { item, push, pr, older, press, decide, stored } = await mounted();
    await push(item("a"));
    await older("a");
    await pr("a");
    await press("task-approve-a");
    expect(screen.queryByTestId("decision-head-app-5")).toBeNull();
    await press("decision-submit");
    expect(decide).toHaveBeenCalledWith("a", "approve", [{ repository: "app", number: 9, head: HEAD }], undefined);
    expect((await stored("a")).decision).toMatchObject({ kind: "approve" });
  });

  it("has nothing to approve when the latest pull request is closed, though an older one is open", async () => {
    const { item, push, pr, older, press, note, decide, stored } = await mounted();
    await push(item("a"));
    await older("a");
    await pr("a", { state: "closed" });
    await openTaskMenu("a");
    expect(screen.getByTestId("task-approve-a")).toBeDisabled();
    expect(screen.getByTestId("task-approve-why-a")).toHaveTextContent("There is no open pull request to approve.");
    await press("task-changes-a");
    await note("Open it again");
    await press("decision-submit");
    expect(decide).toHaveBeenCalledWith("a", "request_changes", [], "Open it again");
    expect((await stored("a")).phase).toBe("implement");
  });

  it("offers no decision while the item waits to go back with the changes asked for", async () => {
    const { mock, item, push, pr, press, note, stored } = await mounted();
    await push(item("a"), ...["x", "y", "z"].map((id) => item(id, { phase: "implement", waiting: null })));
    await pr("a");
    await press("task-changes-a");
    await note("Rename the flag.");
    await press("decision-submit");
    // IMPLEMENT is at its limit of 2 with one more returned: the item keeps its place until one leaves.
    expect(await stored("a")).toMatchObject({ phase: "review_ship", returning: true, waiting: { cause: "phase", phase: "implement" }, decision: { kind: "changes" } });
    expect(screen.queryByTestId("decision-dialog")).toBeNull();
    expect(screen.getByTestId("task-returning-a")).toBeTruthy();
    await openTaskMenu("a");
    for (const action of ["approve", "changes", "reject"]) expect(screen.queryByTestId(`task-${action}-a`)).toBeNull();
    await expect(mock.api.orchestrator.decideTask("a", "approve", [{ repository: "app", number: 9, head: HEAD }])).rejects.toMatchObject({ reason: "already_decided" });
  });

  it("approves no commit that was not read yet, and says so in the open dialog", async () => {
    const { item, push, pr, press, decide } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-approve-a");
    expect(screen.queryByTestId("decision-why")).toBeNull();
    await pr("a", { key: `${PROJECT}/lib#3`, repository: "lib", number: 3, head: null, head_full: null });
    await press("decision-refresh");
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
    expect(screen.getByTestId("decision-why")).toHaveTextContent("The commits of its pull request were not read yet.");
    await pr("a", { key: `${PROJECT}/lib#3`, repository: "lib", number: 3, head_full: NEXT });
    await press("decision-refresh");
    expect(screen.queryByTestId("decision-why")).toBeNull();
    await press("decision-submit");
    expect(decide).toHaveBeenCalledWith("a", "approve", [{ repository: "app", number: 9, head: HEAD }, { repository: "lib", number: 3, head: NEXT }], undefined);
  });

  it("says why the open dialog cannot approve any more", async () => {
    const { mock, item, push, pr, press } = await mounted();
    await push(item("a"));
    await pr("a");
    await press("task-approve-a");
    await act(async () => mock.control.setRole("operator"));
    expect(screen.getByTestId("decision-why")).toHaveTextContent("Only an owner can approve.");
    await act(async () => mock.control.setRole("owner"));
    await pr("a", { state: "closed" });
    await press("decision-refresh");
    expect(screen.getByTestId("decision-submit")).toBeDisabled();
    expect(screen.getByTestId("decision-why")).toHaveTextContent("There is no open pull request to approve.");
  });

  it("offers a decision in REVIEW/SHIP only, on the coordinator's own items, and again after earlier changes", async () => {
    const { second, item, push, pr, press, stored } = await mounted();
    await push(item("c", { phase: "ci" }), item("d", { phase: "done", holds_slot: false }), item("o", { coordinator: second }), item("m", { decision: { kind: "auto", at: 7, merging: true } }));
    for (const id of ["c", "o", "m"]) await openTaskMenu(id);
    for (const id of ["c", "o", "m"]) expect(screen.queryByTestId(`task-reject-${id}`)).toBeNull();
    await push(item("a", { decision: { kind: "changes", by: "Ann", at: 7, merging: false } }));
    await pr("a");
    await press("task-approve-a");
    await press("decision-submit");
    expect((await stored("a")).decision).toMatchObject({ kind: "approve" });
  });
});

describe("what an item in review shows (#2814 FR-044, FR-046, FR-047)", () => {
  const approve = { kind: "approve", by: "Ann", at: 7, merging: false } as const;

  it("shows since when it is there, who approved, a merge under way and one that ran without approval", async () => {
    const { item, push } = await mounted();
    await push(
      item("a", { decision: approve, waiting: { cause: "github_review" } }),
      item("m", { decision: { ...approve, merging: true }, waiting: null }),
      item("x", { phase: "done", holds_slot: false, waiting: null, decision: { kind: "auto", at: 7, merging: false } }),
      item("y", { phase: "done", holds_slot: false, waiting: null, merged_without_approval: true }),
    );
    expect(screen.getByTestId("task-since-a")).toBeTruthy();
    expect(screen.getByTestId("task-decision-a")).toHaveTextContent(/Approved by Ann$/);
    expect(screen.getByTestId("task-wait-a")).toHaveTextContent(/Waits for a review on GitHub$/);
    expect(screen.getByTestId("task-merging-m")).toHaveTextContent(/Merging now$/);
    await act(async () => void fireEvent.press(screen.getByLabelText("Show Done")));
    expect(screen.getByTestId("task-decision-x")).toHaveTextContent(/Merged automatically, without an approval$/);
    expect(screen.getByTestId("task-unapproved-y")).toHaveTextContent(/Merged on GitHub without the owner's approval$/);
  });

  it("tries a refused merge again, with GitHub's reason in view", async () => {
    const { mock, item, push, press } = await mounted();
    const retry = jest.spyOn(mock.api.orchestrator, "retryMerge");
    await push(item("a", { decision: { ...approve, error: "Resource not accessible" }, waiting: { cause: "merge_refused" } }), item("b", { decision: approve, waiting: { cause: "checks" } }));
    expect(screen.getByTestId("task-decision-error-a")).toHaveTextContent(/GitHub says: Resource not accessible$/);
    await openTaskMenu("b");
    expect(screen.queryByTestId("task-retry-b")).toBeNull();
    await press("task-retry-a");
    expect(retry).toHaveBeenCalledWith("a");
    expect(screen.queryByTestId("task-decision-error-a")).toBeNull();
    // A draft that could not be made ready: the reason is a code, said in words.
    await push(item("d", { decision: { ...approve, error: "no_access" }, waiting: { cause: "draft" } }));
    expect(screen.getByTestId("task-wait-d")).toHaveTextContent(/The pull request is still a draft$/);
    expect(screen.getByTestId("task-decision-error-d")).toHaveTextContent(/The project's GitHub token may not do this\.$/);
    await openTaskMenu("d");
    expect(screen.getByTestId("task-retry-d")).toBeTruthy();
  });

  it("tries again also while a merge that was sent cannot be read back", async () => {
    const { item, push, press, stored } = await mounted();
    await push(item("a", { decision: { ...approve, merging: true, error: "unavailable" }, waiting: null }), item("b", { decision: { ...approve, merging: true }, waiting: null }));
    await openTaskMenu("b");
    expect(screen.queryByTestId("task-retry-b")).toBeNull();
    await press("task-retry-a");
    expect((await stored("a")).decision).toEqual({ ...approve, merging: true });
    expect(screen.queryByTestId("task-decision-error-a")).toBeNull();
  });

  it("keeps an approved item in place and says why while GitHub cannot be read", async () => {
    const { item, push } = await mounted();
    await push(item("a", { decision: approve, waiting: { cause: "github_unreadable", reason: "rate_limited" } }));
    expect(screen.getByTestId("task-wait-a")).toHaveTextContent(/GitHub's request limit/);
    expect(screen.getByTestId("task-decision-a")).toHaveTextContent(/Approved by Ann$/);
  });

  it("puts an overdue item under Needs you with what it waits for, and in the badge", async () => {
    const { second, item, push, press } = await mounted();
    await push(item("a", { review_overdue: true }), item("b"), item("o", { coordinator: second, review_overdue: true }));
    // The board starts without the right column (3069 FR-202).
    await press("desk-side-toggle");
    expect(screen.queryByTestId("needs-you-empty")).toBeNull();
    const card = within(screen.getByTestId("needs-you-review-a"));
    expect(card.getByText("Task a")).toBeTruthy();
    expect(card.getByText("Waits for the owner's approval")).toBeTruthy();
    for (const id of ["b", "o"]) expect(screen.queryByTestId(`needs-you-review-${id}`)).toBeNull();
    expect(screen.getByTestId("coordinator-row-badge-payments")).toHaveTextContent("1");
    await press("coordinator-tab-kanban");
    expect(screen.getByTestId("task-overdue-a")).toHaveTextContent(/Waits here longer than the reminder time$/);
    await push(item("a", { review_overdue: false }));
    expect(screen.queryByTestId("needs-you-review-a")).toBeNull();
    expect(screen.getByTestId("needs-you-empty")).toBeTruthy();
  });

  it("says in the board's header that a project merges without approval", async () => {
    const { mock } = await mounted();
    expect(screen.queryByTestId(`board-${PROJECT}-unapproved`)).toBeNull();
    await act(async () => void (await mock.api.orchestrator.updateProject(PROJECT, { requireApproval: false })));
    expect(screen.getByTestId(`board-${PROJECT}-unapproved`)).toHaveTextContent(/Merges without approval$/);
  });
});
