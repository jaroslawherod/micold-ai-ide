// #2989 US1 s1 to s4, FR-001 to FR-003: which coordinator the desk shows, and that all of it changes together.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { preferences } from "../../../../src/platform/preferences";
import { LAST_KEY, WINDOW_KEY } from "../../../../src/features/coordination/desk/selection";
import { localeStore } from "../../../../src/i18n/localeStore";
import { back, routerCalls } from "../../../support/mockRouter";
import { childRow, openDesk, press, push, questionRow, run, taskRow, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ sideHidden: false, wideSideShown: false });
});

// The top bar's name (3069): the coordinator shown.
const named = (name: string) => {
  const title = screen.queryByTestId("coordinator-name");
  return title?.props.children === name ? title : null;
};

it("shows loading before the first snapshot, and neither an empty state nor a redirect", async () => {
  const mock = createMockApi();
  jest.spyOn(mock.api.orchestrator, "getSnapshot").mockReturnValue(new Promise(() => {}));
  await openDesk(mock, {});
  expect(screen.getByTestId("desk-loading")).toBeTruthy();
  expect(screen.queryByTestId("desk-empty")).toBeNull();
  expect(routerCalls.replace).not.toHaveBeenCalled();
});

it("with no coordinators shows the empty state", async () => {
  await openDesk(createMockApi(), {});
  expect(screen.getByTestId("desk-empty")).toBeTruthy();
  expect(routerCalls.replace).not.toHaveBeenCalled();
  await press("desk-empty-new");
  expect(screen.getByTestId("new-coordinator-dialog")).toBeTruthy();
});

it("with no coordinators a viewer reads that it is read only, has no New coordinator, and keeps All sessions", async () => {
  const mock = createMockApi();
  await openDesk(mock, {});
  await act(async () => mock.control.setRole("viewer"));
  expect(screen.getAllByTestId("coordinator-read-only")).toHaveLength(1);
  expect(screen.queryByTestId("desk-empty-new")).toBeNull();
  expect(screen.queryByTestId("new-coordinator-action")).toBeNull();
  expect(screen.getByTestId("all-sessions-entry")).toBeTruthy();
});

it("without an id opens the one shown last, keeping other parameters, and writes both keys", async () => {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  window.localStorage.setItem(LAST_KEY, ids.beta!);
  await openDesk(mock, { x: "1" });
  expect(routerCalls.replace).toHaveBeenCalledWith({ pathname: "/coordinator", params: { x: "1", id: ids.beta } });
  expect(named("beta")).toBeTruthy();
  expect(window.sessionStorage.getItem(WINDOW_KEY)).toBe(ids.beta);
});

it("replaces an unknown id by the first, not by the one remembered", async () => {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  window.localStorage.setItem(LAST_KEY, ids.beta!);
  await openDesk(mock, { id: "gone" });
  expect(routerCalls.replace).toHaveBeenCalledWith({ pathname: "/coordinator", params: { id: ids.alpha } });
  expect(window.localStorage.getItem(LAST_KEY)).toBe(ids.alpha);
});

it("switching changes the header and chat together, a draft does not cross over, and Back returns", async () => {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  await openDesk(mock, { id: ids.alpha! });
  await run(mock, ids.alpha!, 0);
  await run(mock, ids.beta!, 1);
  await act(async () => void fireEvent.changeText(screen.getByLabelText("Prompt"), "for alpha"));
  await press("coordinator-row-beta");
  expect(named("beta")).toBeTruthy();
  expect(named("alpha")).toBeNull();
  expect(screen.getByTestId("coordinator-chat").props.accessibilityLabel).toBe("beta");
  expect(screen.queryByDisplayValue("for alpha")).toBeNull();
  expect(window.localStorage.getItem(LAST_KEY)).toBe(ids.beta);
  await act(async () => back());
  expect(named("alpha")).toBeTruthy();
});

it("switching changes Needs you, Workers and Queue with the coordinator", async () => {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  await openDesk(mock, { id: ids.alpha! });
  for (const [name, n] of [["alpha", "1"], ["beta", "2"]] as const) {
    const id = ids[name]!;
    await push(
      mock,
      { type: "question", value: questionRow(id, `q${n}`) },
      { type: "child", value: childRow(id, `u${n}`) },
      { type: "task", value: taskRow(id, `t${n}`, { title: `queued ${name}` }) },
    );
  }
  const shows = (n: "1" | "2", queued: string) => {
    const other = n === "1" ? "2" : "1";
    expect(screen.getByTestId(`question-q${n}`)).toBeTruthy();
    expect(screen.queryByTestId(`question-q${other}`)).toBeNull();
    expect(screen.getByTestId(`desk-worker-u${n}`)).toBeTruthy();
    expect(screen.queryByTestId(`desk-worker-u${other}`)).toBeNull();
    expect(within(screen.getByTestId("desk-queue")).getByText(`queued ${queued}`)).toBeTruthy();
    expect(within(screen.getByTestId("desk-queue")).queryByText(`queued ${queued === "alpha" ? "beta" : "alpha"}`)).toBeNull();
  };
  shows("1", "alpha");
  await press("coordinator-row-beta");
  shows("2", "beta");
});

// 3069 US5, FR-202, FR-203: the right column can be hidden, and starts hidden on the board.
describe("hiding the side column", () => {
  const side = () => screen.queryByTestId("desk-side");

  it("hides and shows it from the bar, and keeps the choice", async () => {
    const { mock, ids } = await withCoordinators("alpha");
    await openDesk(mock, { id: ids.alpha! });
    expect(side()).toBeTruthy();
    await press("desk-side-toggle");
    expect(side()).toBeNull();
    expect(window.localStorage.getItem("micold.desk.sideHidden")).toBe("true");
    await press("desk-side-toggle");
    expect(side()).toBeTruthy();
    expect(window.localStorage.getItem("micold.desk.sideHidden")).toBe("false");
  });

  it("is hidden on the board until shown there, apart from the chat's choice", async () => {
    const { mock, ids } = await withCoordinators("alpha");
    await openDesk(mock, { id: ids.alpha! });
    await press("coordinator-tab-kanban");
    expect(side()).toBeNull();
    await press("desk-side-toggle");
    expect(side()).toBeTruthy();
    expect(window.localStorage.getItem("micold.desk.wideSideShown")).toBe("true");
    expect(preferences.getState().sideHidden).toBe(false);
    await press("coordinator-tab-chat");
    expect(side()).toBeTruthy();
  });

  it("is hidden on the Workers view until shown there, by the board's choice", async () => {
    const { mock, ids } = await withCoordinators("alpha");
    await openDesk(mock, { id: ids.alpha! });
    await press("coordinator-tab-children");
    expect(side()).toBeNull();
    await press("desk-side-toggle");
    expect(side()).toBeTruthy();
    await press("coordinator-tab-kanban");
    expect(side()).toBeTruthy();
    await press("desk-side-toggle");
    await press("coordinator-tab-children");
    expect(side()).toBeNull();
    expect(preferences.getState().sideHidden).toBe(false);
  });

  it("goes from a worker's row to its question in the Needs you view while the column is hidden", async () => {
    const { mock, ids } = await withCoordinators("alpha");
    await openDesk(mock, { id: ids.alpha! });
    await push(mock, { type: "question", value: questionRow(ids.alpha!, "q1") }, { type: "child", value: childRow(ids.alpha!, "u1", { state: "waiting_on_user", question: "q1" }) });
    await press("coordinator-tab-children");
    await press("child-question-u1");
    expect(within(screen.getByTestId("desk-view")).getByTestId("question-q1")).toBeTruthy();
  });

  it("with the column hidden, one press shows what needs you, and the menu has the queue", async () => {
    preferences.setState({ sideHidden: true });
    const { mock, ids } = await withCoordinators("alpha");
    await openDesk(mock, { id: ids.alpha! });
    await push(mock, { type: "question", value: questionRow(ids.alpha!, "q1") });
    expect(screen.queryByTestId("question-q1")).toBeNull();
    await press("desk-needs-badge");
    expect(screen.getByTestId("question-q1")).toBeTruthy();
    await press("desk-view-back");
    await press("desk-menu");
    expect(screen.getByTestId("desk-open-needs")).toBeTruthy();
    await press("desk-open-queue");
    expect(screen.getByTestId("desk-queue-empty")).toBeTruthy();
    expect(screen.getByTestId("coordinator-tab-children")).toBeTruthy();
  });
});
