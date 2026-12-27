// #2811: change a coordinator's and its workers' model and effort, and see them.
import { act, fireEvent, screen, waitFor } from "@testing-library/react-native";
import type { Session } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { shownChoice } from "../../../src/features/coordination/child";
import { localeStore } from "../../../src/i18n/localeStore";
import { openDesk, press, PROJECT, push, questionRow, setRuntime } from "./desk/support";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

const mockWindow = { width: 1440, height: 900, scale: 1, fontScale: 1 };
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => mockWindow }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

describe("shownChoice", () => {
  const session = (over: Partial<Session>) => ({ kind: "structured", ...over }) as Session;

  it("takes the reported model, then the session's choice", () => {
    expect(shownChoice(session({ model: "opus", reportedModel: "claude-opus-x", effort: "high" }))).toEqual({ model: "claude-opus-x", effort: "high" });
    expect(shownChoice(session({ model: "opus" }))).toEqual({ model: "opus", effort: "default" });
  });

  it("shows what is stored only while there is no session, and Default for a terminal", () => {
    const stored = { model: "sonnet", effort: "low" };
    expect(shownChoice(undefined, stored)).toEqual(stored);
    expect(shownChoice(session({}), stored)).toEqual({ model: "default", effort: "default" });
    expect(shownChoice(session({ kind: "terminal", model: "opus" }))).toEqual({ model: "default", effort: "default" });
  });
});

const own = () => screen.getByTestId("coordinator-choices");
const workers = () => screen.getByTestId("coordinator-worker-choices-shown");

async function desk(width: number) {
  mockWindow.width = width;
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT], { model: "opus", effort: "high" });
  await openDesk(mock, { id });
  return { mock, id };
}

const edit = async () => {
  await press("desk-menu");
  await press("coordinator-edit");
  await waitFor(() => expect(screen.getByRole("checkbox", { checked: true })).toBeTruthy());
};
const save = () => press("new-coordinator-submit");

describe("a coordinator's choices on the desk", () => {
  it.each([1440, 700, 390])("at %i shows them, and a change of the workers' default is sent alone and shown", async (width) => {
    const { mock, id } = await desk(width);
    expect(own()).toHaveTextContent("Coordinator: model Opus, effort High");
    expect(workers()).toHaveTextContent("New workers: model Default, effort Default");

    const projects = jest.spyOn(mock.api.orchestrator, "setCoordinatorProjects");
    const choices = jest.spyOn(mock.api.orchestrator, "setCoordinatorChoices");
    await press("desk-menu");
    expect(screen.getByText("Edit projects and models")).toBeTruthy();
    await press("desk-menu");
    await edit();
    await press("coordinator-worker-choices-model");
    await press("coordinator-worker-choices-model-sonnet");
    await save();
    expect(choices).toHaveBeenCalledWith(id, { model: "opus", effort: "high", worker_model: "sonnet" });
    expect(projects).not.toHaveBeenCalled();
    await waitFor(() => expect(workers()).toHaveTextContent("New workers: model Sonnet, effort Default"));
  });

  it.each([
    [390, false],
    [700, true],
  ])("at %i, above the chat while a question waits: %s; in a view and once answered they show", async (width, shown) => {
    const { mock, id } = await desk(width);
    await push(mock, { type: "question", value: questionRow(id, "q1") });
    expect(screen.queryByTestId("coordinator-choices") !== null).toBe(shown);
    await press("desk-needs-badge");
    expect(own()).toBeTruthy();
    await press("desk-view-back");
    await push(mock, { type: "question", value: questionRow(id, "q1", { status: "answered", answered_by: { kind: "coordinator" }, answer: "next" }) });
    expect(own()).toBeTruthy();
  });

  it("shows what the running session's CLI reported instead of what is stored", async () => {
    const { mock, id } = await desk(1440);
    const session = (await mock.api.orchestrator.getSnapshot()).sessions.find((s) => s.kind === "structured")!;
    await push(mock, { type: "session", value: { ...session, model: "sonnet", reportedModel: "haiku", effort: "low" } as Session });
    await setRuntime(mock, id, { state: "running", attempts: 0, session: session.id });
    expect(own()).toHaveTextContent("Coordinator: model Haiku, effort Low");
  });

  it("keeps the pickers off while the change is being saved, each named by its whole label", async () => {
    const { mock } = await desk(1440);
    let saved: () => void = () => undefined;
    jest.spyOn(mock.api.orchestrator, "setCoordinatorChoices").mockImplementation(() => new Promise((done) => (saved = () => done(undefined as never))));
    await edit();
    const pickers = ["coordinator-own-choices-model", "coordinator-own-choices-effort", "coordinator-worker-choices-model", "coordinator-worker-choices-effort"];
    for (const id of pickers) expect(screen.getByTestId(id)).toBeEnabled();
    expect(screen.getByTestId("coordinator-worker-choices-effort")).toHaveAccessibleName("Effort: Default");
    await press("coordinator-worker-choices-model");
    await press("coordinator-worker-choices-model-sonnet");
    await save();
    for (const id of pickers) expect(screen.getByTestId(id)).toBeDisabled();
    await press("coordinator-worker-choices-effort");
    expect(screen.queryByTestId("coordinator-worker-choices-effort-low")).toBeNull();
    await act(async () => saved());
    await waitFor(() => expect(screen.queryByTestId("new-coordinator-dialog")).toBeNull());
  });

  it("refuses an emptied selection, and sends the projects alone when only they changed", async () => {
    const { mock, id } = await desk(1440);
    const projects = jest.spyOn(mock.api.orchestrator, "setCoordinatorProjects");
    const choices = jest.spyOn(mock.api.orchestrator, "setCoordinatorChoices");
    await edit();
    const toggle = () => act(async () => void fireEvent.press(screen.getByRole("checkbox")));
    await toggle();
    await save();
    expect(screen.getByTestId("new-coordinator-failure")).toHaveTextContent("Tick at least one project.");
    await toggle();
    await save();
    expect(projects).toHaveBeenCalledWith(id, [PROJECT]);
    expect(choices).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByTestId("new-coordinator-dialog")).toBeNull());
  });
});
