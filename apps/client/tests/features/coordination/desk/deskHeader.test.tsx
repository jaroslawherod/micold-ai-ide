// #2989 US4, FR-006, FR-008: the selected coordinator's tabs and menu. The cases of the former coordinator page.
import { act, fireEvent, screen, waitFor } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import en from "../../../../src/i18n/en.json";
import { coordinatorTabKey } from "../../../../src/features/coordination/useCoordinatorTab";
import { localeStore } from "../../../../src/i18n/localeStore";
import { childRow, openDesk, press, PROJECT, push, questionRow, run, setRuntime, taskRow, withCoordinators } from "./support";
import { preferences } from "../../../../src/platform/preferences";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  preferences.setState({ sideHidden: false, wideSideShown: false });
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

async function desk(tabs: Record<string, string> = {}) {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  for (const [name, tab] of Object.entries(tabs)) window.localStorage.setItem(coordinatorTabKey(ids[name]!), tab);
  await openDesk(mock, { id: ids.alpha! });
  return { mock, ids, id: ids.alpha! };
}
const label = (text: string) => act(async () => void fireEvent.press(screen.getByText(text)));

it("shows one tab at a time, Chat first, and remembers each coordinator's", async () => {
  const { id } = await desk();
  expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
  await press("coordinator-tab-kanban");
  expect(screen.getByTestId("coordinator-board")).toBeTruthy();
  expect(screen.queryByTestId("coordinator-chat")).toBeNull();
  expect(window.localStorage.getItem(coordinatorTabKey(id))).toBe("kanban");
  await press("coordinator-row-beta");
  expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
  await press("coordinator-row-alpha");
  expect(screen.getByTestId("coordinator-board")).toBeTruthy();
  await press("coordinator-tab-children");
  expect(screen.getByTestId("coordinator-children")).toBeTruthy();
});

it.each(["inbox", "nonsense"])("a stored tab %s reads as Chat", async (tab) => {
  await desk({ alpha: tab });
  expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
});

it("offers Start, then Start again, and neither while it runs or starts", async () => {
  const { mock, id } = await desk({ alpha: "kanban" });
  const start = jest.spyOn(mock.api.orchestrator, "startCoordinatorSession");
  const again = jest.spyOn(mock.api.orchestrator, "startCoordinator");
  await press("desk-menu");
  await press("coordinator-start");
  expect(start).toHaveBeenCalledWith(id);
  await setRuntime(mock, id, { state: "failed", attempts: 1, cause: "session_ended" });
  await press("desk-menu");
  await press("coordinator-start-again");
  expect(again).toHaveBeenCalledWith(id);
  for (const state of ["running", "starting", "recovering", "removing"]) {
    await setRuntime(mock, id, { state, attempts: 0 });
    await press("desk-menu");
    expect(screen.getByTestId("coordinator-edit")).toBeTruthy();
    expect(screen.queryByTestId("coordinator-start")).toBeNull();
    expect(screen.queryByTestId("coordinator-start-again")).toBeNull();
    await press("coordinator-edit");
    await label("Cancel");
  }
});

it("shows a refused start in words", async () => {
  const { mock } = await desk({ alpha: "kanban" });
  jest.spyOn(mock.api.orchestrator, "startCoordinatorSession").mockRejectedValue(new ApiError("forbidden"));
  await press("desk-menu");
  await press("coordinator-start");
  expect(screen.getByTestId("coordinator-failure")).toHaveTextContent(en["error.forbidden"]);
});

it("edits the projects, then removes after its confirmation and goes to another coordinator", async () => {
  const { mock, id } = await desk();
  const edit = jest.spyOn(mock.api.orchestrator, "setCoordinatorProjects");
  await press("desk-menu");
  await press("coordinator-edit");
  await label("Save");
  await waitFor(() => expect(screen.queryByTestId("new-coordinator-dialog")).toBeNull());
  expect(edit).toHaveBeenCalledWith(id, [PROJECT], undefined);
  await press("desk-menu");
  await press("coordinator-remove");
  await label(en["coordinator.remove.yes"]);
  expect((await mock.api.orchestrator.listCoordinators()).some((c) => c.id === id)).toBe(false);
  expect(screen.getByTestId("coordinator-chat").props.accessibilityLabel).toBe("beta");
});

it("names each token use after its scope and sets the coordinator's actions apart", async () => {
  const { mock, id } = await desk();
  await run(mock, id);
  await press("desk-menu");
  expect(screen.getByTestId("token-use-action")).toHaveTextContent(/Session token use/);
  expect(screen.getByTestId("coordinator-token-use")).toHaveTextContent(/Coordinator token use/);
  expect(screen.getByTestId("coordinator-remove")).toHaveTextContent(/Remove coordinator/);
  expect(screen.queryByText("Rename worktree")).toBeNull();
  expect(screen.getByTestId("desk-open-queue-divider")).toBeTruthy();
});

it("a viewer's menu only reads", async () => {
  const { mock } = await desk();
  await act(async () => mock.control.setRole("viewer"));
  await press("desk-menu");
  expect(screen.getByTestId("desk-open-state")).toBeTruthy();
  expect(screen.getByTestId("coordinator-token-use")).toBeTruthy();
  expect(screen.queryByTestId("coordinator-edit")).toBeNull();
  expect(screen.queryByTestId("coordinator-remove")).toBeNull();
  expect(screen.getByTestId("coordinator-tab-chat")).toBeTruthy();
});

it("the Workers tab leads to a worker's question at the side", async () => {
  preferences.setState({ wideSideShown: true });
  const { mock, id } = await desk({ alpha: "children" });
  await run(mock, id);
  await push(mock, { type: "child", value: childRow(id, "u1", { state: "waiting_on_user", question: "q1" }) }, { type: "question", value: questionRow(id, "q1") });
  await press("child-question-u1");
  expect(screen.getByTestId("coordinator-children")).toBeTruthy();
  expect(screen.getByTestId("question-q1")).toBeTruthy();
});

it("the Workers tab counts a worker's repositories and folds the finished", async () => {
  const { mock, id } = await desk({ alpha: "children" });
  await push(mock, { type: "child", value: childRow(id, "u1", { workspace: ["api", "web"] }) }, { type: "child", value: childRow(id, "u2", { state: "done" }) });
  expect(screen.getByTestId("child-project-u1")).toHaveTextContent(/2 repositories/);
  expect(screen.queryByTestId("child-state-u2")).toBeNull();
  await press("children-finished-toggle");
  expect(screen.getByTestId("child-state-u2")).toHaveTextContent(en["child.state.done"]);
  await press("children-finished-toggle");
  expect(screen.queryByTestId("child-state-u2")).toBeNull();
});

it("a tab leaves the open worker", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "task", value: taskRow(id, "t1") });
  await press("coordinator-tab-children");
  await press("child-row-u1");
  await press("coordinator-tab-kanban");
  expect(screen.queryByTestId("child-transcript")).toBeNull();
  expect(screen.getByTestId("coordinator-board")).toBeTruthy();
});
