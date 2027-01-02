// 3069 US9 (FR-209): the Workers view is a table that names each worker's task.
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { coordinatorTabKey } from "../../../../src/features/coordination/useCoordinatorTab";
import { localeStore } from "../../../../src/i18n/localeStore";
import { childRow, openDesk, press, PROJECT, push, taskRow, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
const { routerCalls } = require("../../../support/mockRouter");
const mockWindow = { width: 1440, height: 900, scale: 1, fontScale: 1 };
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => mockWindow }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  mockWindow.width = 1440;
});

async function workers() {
  const { mock, ids } = await withCoordinators("alpha");
  window.localStorage.setItem(coordinatorTabKey(ids.alpha!), "children");
  await openDesk(mock, { id: ids.alpha! });
  await push(
    mock,
    { type: "task", value: taskRow(ids.alpha!, "t1", { title: "Fix the parser", unit: "u1", phase: "implement" }) },
    { type: "child", value: childRow(ids.alpha!, "u1", { prs: [{ repository: "api", number: 7 }] }) },
    { type: "child", value: childRow(ids.alpha!, "u2", { last_activity: 0 }) },
  );
  return { mock, id: ids.alpha! };
}

const heads = ["task", "state", "project", "choices", "activity", "prs"];

it("has a row per worker under Task, State, Project, Model and effort, Last activity and Pull requests", async () => {
  await workers();
  expect(screen.getByTestId("children-list").props.role).toBe("table");
  expect(heads.map((h) => screen.getByTestId(`children-list-head-${h}`).props.role)).toEqual(heads.map(() => "columnheader"));
  expect(screen.getByTestId("children-list-head-choices")).toHaveTextContent("Model and effort");
  const named = within(screen.getByTestId("child-line-u1"));
  expect(named.getByTestId("child-name-u1")).toHaveTextContent("Fix the parser");
  expect(named.getByTestId("child-project-u1")).toHaveTextContent(/app · 1 repository/);
  expect(named.getByTestId("child-pr-u1")).toBeTruthy();
});

it("names a worker without a task by its project, and says that it did nothing yet", async () => {
  await workers();
  const unnamed = within(screen.getByTestId("child-line-u2"));
  expect(unnamed.getByTestId("child-name-u2")).toHaveTextContent(PROJECT);
  expect(unnamed.getByText("No activity yet")).toBeTruthy();
});

it("opens the worker from its name", async () => {
  const { mock } = await workers();
  expect(screen.getByTestId("child-row-u1").props.accessibilityLabel).toBe("Open Fix the parser, working");
  expect(mock).toBeTruthy();
  await press("child-row-u1");
  expect(screen.getByTestId("child-transcript")).toBeTruthy();
});

it("stacks a worker's row on a phone, still naming its task", async () => {
  mockWindow.width = 390;
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha!, view: "workers" });
  await push(mock, { type: "task", value: taskRow(ids.alpha!, "t1", { title: "Fix the parser", unit: "u1" }) }, { type: "child", value: childRow(ids.alpha!, "u1") });
  expect(screen.getByTestId("children-list").props.role).toBe("list");
  expect(screen.getByTestId("child-name-u1")).toHaveTextContent("Fix the parser");
});

// M2 review U1 to U4.
const measure = (width: number) => act(async () => void fireEvent(screen.getByTestId("children-list"), "layout", { nativeEvent: { layout: { x: 0, y: 0, width, height: 100 } } }));
const style = (id: string) => StyleSheet.flatten(screen.getByTestId(id).props.style) as { minHeight?: number; alignSelf?: string };

it("stacks under its own width, wider than a phone's", async () => {
  await workers();
  await measure(799);
  expect(screen.getByTestId("children-list").props.role).toBe("list");
  await measure(800);
  expect(screen.getByTestId("children-list").props.role).toBe("table");
});

it.each([1200, 600])("marks the state beside its word at %s px", async (width) => {
  await workers();
  await measure(width);
  const line = within(screen.getByTestId("child-line-u1"));
  expect(line.getByTestId("state-glyph")).toHaveTextContent("\u25cf");
  expect(line.getByTestId("child-state-u1")).toHaveTextContent("working");
});

it.each([
  [1200, 30],
  [600, 40],
])("gives the worker's opener its whole cell at %s px, %s high", async (width, minHeight) => {
  await workers();
  await measure(width);
  expect(style("child-row-u1")).toMatchObject({ minHeight, alignSelf: "stretch" });
});

it("titles the view with a heading", async () => {
  await workers();
  const title = within(screen.getByTestId("coordinator-children")).getByRole("heading", { name: "Workers" });
  expect(title.props["aria-level"]).toBe(2);
  expect(title.props.role).toBe("heading");
  // The bar already says Workers: the view's title has the Board's size, titleMedium.
  expect(StyleSheet.flatten(title.props.style)).toMatchObject({ fontSize: 16 });
});

it("offers a worker's token use in its row's menu, on a phone too", async () => {
  mockWindow.width = 390;
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha!, view: "workers" });
  await push(mock, { type: "task", value: taskRow(ids.alpha!, "t1", { title: "Fix the parser", unit: "u1" }) }, { type: "child", value: childRow(ids.alpha!, "u1") });
  await press("child-menu-u1");
  await press("child-tokens-u1");
  expect(routerCalls.push).toHaveBeenCalledWith({ pathname: "/token-use", params: { of: "task", id: "t1" } });
});

it("does not ask a viewer with no workers to write to the coordinator (#3547)", async () => {
  const { mock, ids } = await withCoordinators("alpha");
  window.localStorage.setItem(coordinatorTabKey(ids.alpha!), "children");
  mock.control.setRole("viewer");
  await openDesk(mock, { id: ids.alpha! });
  expect(screen.getByTestId("children-empty")).toHaveTextContent(/Workers show here once the coordinator starts them\./);
  expect(screen.getByTestId("children-empty")).not.toHaveTextContent(/Give the coordinator/);
});
