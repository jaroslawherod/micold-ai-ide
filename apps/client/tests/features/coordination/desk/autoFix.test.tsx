// #3072 T038: the switch, a task's override, the question for the user's go-ahead and the blocked line.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type QuestionRow, type TaskRow } from "@micold/protocol";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDesk, press, push, questionRow, run, taskRow, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

async function desk(params: Record<string, string> = {}) {
  const { mock, ids } = await withCoordinators("alpha");
  const id = ids.alpha!;
  await openDesk(mock, { id, ...params });
  await run(mock, id);
  const task = (over: Partial<TaskRow> = {}) => push(mock, { type: "task", value: taskRow(id, "t1", { phase: "ci", ...over }) });
  return { mock, id, task };
}

const toggle = (on: boolean) => act(async () => void fireEvent(screen.getByTestId("coordinator-auto-fix"), "valueChange", on));

/** A save that stays open until the test ends it. */
function pending() {
  let refuse!: () => Promise<void>;
  const promise = new Promise<never>((_, reject) => {
    refuse = () => act(async () => reject(new ApiError("internal")));
  });
  return { promise, refuse: () => refuse() };
}

/** The switch is in the coordinator's settings view. */
const settings = () => desk({ view: "settings" });

describe("the coordinator's switch", () => {
  it("is on by default and saves what is set", async () => {
    const { mock, id } = await settings();
    const save = jest.spyOn(mock.api.orchestrator, "setCoordinatorAutoFix");
    expect(screen.getByTestId("coordinator-auto-fix").props.value).toBe(true);
    await toggle(false);
    expect(save).toHaveBeenCalledWith(id, false);
    expect(screen.getByTestId("coordinator-auto-fix").props.value).toBe(false);
  });

  it("says what it does, to the eye and to a screen reader", async () => {
    await settings();
    expect(screen.getByText(en["coordinator.autoFix.hint"])).toBeTruthy();
    expect(screen.getByTestId("coordinator-auto-fix").props.accessibilityLabel).toBe(`${en["coordinator.autoFix.label"]}. ${en["coordinator.autoFix.hint"]}`);
  });

  it("shows what was asked for while it saves, and the stored value again after a failure", async () => {
    const { mock } = await settings();
    const save = pending();
    jest.spyOn(mock.api.orchestrator, "setCoordinatorAutoFix").mockReturnValueOnce(save.promise);
    await toggle(false);
    expect(screen.getByTestId("coordinator-auto-fix").props.value).toBe(false);
    expect(screen.getByTestId("coordinator-auto-fix").props.disabled).toBe(true);
    await save.refuse();
    expect(screen.getByTestId("coordinator-auto-fix").props.value).toBe(true);
    expect(screen.getByTestId("coordinator-auto-fix-failure")).toBeTruthy();
  });

  it("a viewer reads it and cannot set it", async () => {
    const { mock } = await settings();
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.getByTestId("coordinator-auto-fix").props.disabled).toBe(true);
  });
});

describe("a task's override", () => {
  const ID = "task-auto-fix-t1";
  const own = () => screen.getByTestId(ID);
  const flip = (on: boolean) => act(async () => void fireEvent(own(), "valueChange", on));
  const reset = () => screen.queryByTestId(`${ID}-reset`);

  async function board(over: Partial<TaskRow> = {}) {
    const d = await desk();
    await press("coordinator-tab-kanban");
    await d.task(over);
    if (!["done", "failed", "cancelled", "rejected"].includes(over.phase ?? "")) {
      await press("task-menu-t1");
      await press("task-settings-t1");
    }
    return d;
  }

  it("follows the coordinator's value until it is flipped, which sets the task's own", async () => {
    const { mock } = await board();
    const save = jest.spyOn(mock.api.orchestrator, "setTaskAutoFix").mockResolvedValue(undefined as never);
    expect(own().props.value).toBe(true);
    expect(own().props.accessibilityLabel).toBe(`${en["coordinator.autoFix.taskOf"].replace("{title}", taskRow("", "t1").title)}. ${en["coordinator.autoFix.followsCoordinator"]}`);
    expect(screen.getByText(en["coordinator.autoFix.followsCoordinator"])).toBeTruthy();
    expect(reset()).toBeNull();
    await flip(false);
    expect(save).toHaveBeenCalledWith("t1", "off");
  });

  it("shows the value of its own, and goes back to the coordinator's in one press", async () => {
    const { mock } = await board({ auto_fix: { value: "off", in_force: false } });
    const save = jest.spyOn(mock.api.orchestrator, "setTaskAutoFix").mockResolvedValue(undefined as never);
    expect(own().props.value).toBe(false);
    expect(screen.getByText(en["coordinator.autoFix.setForTask"])).toBeTruthy();
    await press(`${ID}-reset`);
    expect(save).toHaveBeenCalledWith("t1", "default");
  });

  it("returns to the stored value after a failed save, and says why", async () => {
    const { mock } = await board();
    const save = pending();
    jest.spyOn(mock.api.orchestrator, "setTaskAutoFix").mockReturnValueOnce(save.promise);
    await flip(false);
    expect(own().props.value).toBe(false);
    expect(own().props.disabled).toBe(true);
    await save.refuse();
    expect(own().props.value).toBe(true);
    expect(screen.getByText(en["coordinator.autoFix.followsCoordinator"])).toBeTruthy();
    expect(screen.getByTestId("task-auto-fix-failure-t1")).toBeTruthy();
  });

  it("is not on a task that ended", async () => {
    await board({ phase: "done", holds_slot: false });
    await act(async () => void fireEvent.press(screen.getByLabelText("Show Done")));
    expect(screen.getByTestId("task-t1")).toBeTruthy();
    await press("task-menu-t1");
    expect(screen.queryByTestId("task-settings-t1")).toBeNull();
  });

  it("a viewer reads it and cannot set it", async () => {
    const { mock } = await board({ auto_fix: { value: "off", in_force: false } });
    await act(async () => mock.control.setRole("viewer"));
    expect(own().props.value).toBe(false);
    expect(own().props.disabled).toBe(true);
    expect(screen.getByText(en["coordinator.autoFix.setForTask"])).toBeTruthy();
    expect(reset()).toBeNull();
  });

  it("says the task waits for the go-ahead, and who left it", async () => {
    const { task } = await board({ blocks: [{ cause: "go_ahead" }], go_ahead: { since: 5 } });
    expect(screen.getByTestId("task-block-t1-go_ahead")).toHaveTextContent(`Blocked: ${en["board.block.goAhead"]}`, { exact: false });
    await task({ blocks: [{ cause: "go_ahead" }], go_ahead: { since: 5, left_by: "Ola" } });
    expect(screen.getByTestId("task-block-t1-go_ahead")).toHaveTextContent(`Blocked: ${en["board.block.goAheadLeft"].replace("{name}", "Ola")}`, { exact: false });
  });
});

describe("the question for the go-ahead", () => {
  const about: NonNullable<QuestionRow["go_ahead"]> = {
    task: "t1",
    title: "Composer",
    prs: [
      { pr: "acme-org/app#7", head: "abc1234", url: "https://github.com/acme-org/app/pull/7", failed: true, conflict: true, base: "main", checks: [{ name: "build", url: "javascript:alert(1)" }] },
      { pr: "acme-org/app#8", head: "def5678", failed: true, conflict: false },
    ],
  };

  async function asked() {
    const d = await desk();
    await d.task({ blocks: [{ cause: "go_ahead" }], go_ahead: { since: 5 } });
    const question = questionRow(d.id, "q1", { options: ["Go on", "Leave it"], user_only: true, go_ahead: about });
    await push(d.mock, { type: "question", value: question });
    return { ...d, question, card: () => within(screen.getByTestId("question-q1")) };
  }

  it("says what is wrong with each pull request and takes no words of the user's own", async () => {
    const { card } = await asked();
    const body = within(card().getByTestId("question-go-ahead-q1"));
    expect(body.getByText("acme-org/app#7")).toBeTruthy();
    expect(body.getByText("build")).toBeTruthy();
    expect(body.getByText(en["question.goAhead.failed"])).toBeTruthy();
    expect(body.getByText(en["question.goAhead.failedUnnamed"])).toBeTruthy();
    expect(body.getByText(en["question.goAhead.conflict"].replace("{base}", "main"))).toBeTruthy();
    // Only the safe address is a link.
    expect(body.getAllByRole("link")).toHaveLength(1);
    expect(card().queryByTestId("question-own-q1")).toBeNull();
    expect(card().queryByTestId("question-text-q1")).toBeNull();
  });

  it("goes on in one press", async () => {
    const { mock } = await asked();
    const sent = jest.spyOn(mock.api.orchestrator, "answerQuestion");
    await act(async () => void fireEvent.press(screen.getByText(en["question.goAhead.goOn"])));
    expect(sent).toHaveBeenCalledWith("q1", { option: "Go on" });
    expect(screen.queryByTestId("question-q1")).toBeNull();
  });

  it("a viewer has no control", async () => {
    const { mock, card } = await asked();
    await act(async () => mock.control.setRole("viewer"));
    expect(card().queryByText(en["question.goAhead.goOn"])).toBeNull();
    expect(card().queryByText(en["question.goAhead.leaveIt"])).toBeNull();
  });

  it("says it closed by itself when the answer comes too late, until it is hidden", async () => {
    const { mock, question, card } = await asked();
    jest.spyOn(mock.api.orchestrator, "answerQuestion").mockImplementationOnce(async () => {
      const closed = { ...question, go_ahead: undefined };
      mock.control.pushBatch([{ kind: "upsert", entity: { type: "question", value: { ...closed, status: "dismissed" } } }]);
      throw new ApiError("refused", "question_closed");
    });
    await act(async () => void fireEvent.press(screen.getByText(en["question.goAhead.goOn"])));
    expect(card().getByTestId("question-answered-q1")).toHaveTextContent(en["question.goAhead.closed"]);
    expect(card().getByTestId("question-go-ahead-q1")).toBeTruthy();
    expect(card().queryByTestId("question-failure-q1")).toBeNull();
    await press("question-seen-q1");
    expect(screen.queryByTestId("question-q1")).toBeNull();
  });
});
