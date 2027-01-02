// #2989 US6, FR-018, FR-019: the desk's phone and compact layouts, the item area and the views named in the address.
import { ApiError } from "@micold/protocol";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { StyleSheet } from "react-native";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { preferences } from "../../../../src/platform/preferences";
import { DESK_WORKERS_MIN_HEIGHT } from "../../../../src/theme/layout";
import { back, routerCalls } from "../../../support/mockRouter";
import { childRow, openDesk, press, push, questionRow, run, taskRow, withCoordinators, type Mock } from "./support";

const mockWindow = { width: 390, height: 800, scale: 1, fontScale: 1 };
jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => mockWindow }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ drawerCollapsed: false, drawerWidth: 300 });
});

async function desk(width: number, params: Record<string, string> = {}) {
  mockWindow.width = width;
  const { mock, ids } = await withCoordinators("alpha", "beta");
  await openDesk(mock, { id: ids.alpha!, ...params });
  await run(mock, ids.alpha!, 0);
  return { mock, ids, id: ids.alpha! };
}
const two = (mock: Mock, id: string) =>
  push(mock, { type: "question", value: questionRow(id, "q1", { options: ["main"] }) }, { type: "question", value: questionRow(id, "q2", { created_at: 2, options: ["main"] }) });
const has = (testID: string) => screen.queryByTestId(testID) !== null;

it.each([
  // width, drawer, collapsed, layout
  [320, 300, false, "phone"],
  [599, 300, false, "phone"],
  [600, 480, false, "compact"],
  [1099, 300, false, "compact"],
  [1100, 300, false, "full"],
  [1279, 480, false, "compact"],
  [1280, 480, false, "full"],
  [880, 300, true, "full"],
  [860, 300, true, "compact"],
] as const)("at %i with a drawer of %i (collapsed: %s) is %s", async (width, drawerWidth, drawerCollapsed, layout) => {
  preferences.setState({ drawerCollapsed, drawerWidth });
  const { mock, id } = await desk(width);
  await two(mock, id);
  expect({ side: has("desk-side"), item: has("desk-item-area"), tabs: has("coordinator-tab-chat"), badge: has("desk-needs-badge") }).toEqual(
    layout === "full" ? { side: true, item: false, tabs: true, badge: false } : { side: false, item: true, tabs: layout === "compact", badge: true },
  );
});

it("shows the first waiting item in a region of its own, its mark outside it, and the next after an answer", async () => {
  const { mock, id } = await desk(390);
  expect(has("desk-item-area")).toBe(false);
  expect(has("desk-needs-badge")).toBe(false);
  await two(mock, id);
  const area = screen.getByTestId("desk-item-area");
  expect(area.props.accessibilityLabel).toBe(en["coordinator.page.needsYou"]);
  expect(area.props.tabIndex).toBe(0);
  expect(area).toHaveStyle({ maxHeight: 280 });
  expect(within(area).getByTestId("question-q1")).toBeTruthy();
  expect(within(area).queryByTestId("needs-you-position")).toBeNull();
  expect(has("question-q2")).toBe(false);
  expect(screen.getByTestId("needs-you-position")).toHaveTextContent(/1 of 2$/);
  await act(async () => void fireEvent.press(screen.getByLabelText("Answer main")));
  expect(has("question-q1")).toBe(false);
  expect(screen.getByTestId("question-q2")).toBeTruthy();
  expect(screen.getByTestId("needs-you-position")).toHaveTextContent(/1 of 1$/);
  await act(async () => void fireEvent.press(screen.getByLabelText("Answer main")));
  expect(has("desk-item-area")).toBe(false);
  expect(has("needs-you-position")).toBe(false);
});

it("an answer that comes second leaves the place to the next question, and goes when it was seen", async () => {
  const { mock, id } = await desk(390);
  await two(mock, id);
  jest.spyOn(mock.api.orchestrator, "answerQuestion").mockImplementationOnce(async () => {
    mock.control.pushBatch([{ kind: "upsert", entity: { type: "question", value: questionRow(id, "q1", { options: ["main"], status: "answered", answered_by: { kind: "user", name: "Ola" }, answer: "next" }) } }]);
    throw new ApiError("refused", "already_answered");
  });
  await act(async () => void fireEvent.press(within(screen.getByTestId("question-q1")).getByLabelText("Answer main")));
  const cards = () => within(screen.getByTestId("desk-item-area")).queryAllByTestId(/^question-q\d$/).map((n) => n.props.testID as string);
  expect(cards()).toEqual(["question-q2", "question-q1"]);
  expect(screen.getByTestId("question-failure-q1")).toHaveTextContent(en["refusal.question.alreadyAnswered"]);
  expect(screen.getByTestId("needs-you-position")).toHaveTextContent(/1 of 1$/);
  await act(async () => void fireEvent.press(within(screen.getByTestId("question-q2")).getByLabelText("Answer main")));
  expect(cards()).toEqual(["question-q1"]);
  expect(has("needs-you-position")).toBe(false);
  await press("question-seen-q1");
  expect(has("desk-item-area")).toBe(false);
});

it("a line ends the item's area while there is more of it below", async () => {
  const { mock, id } = await desk(390);
  await two(mock, id);
  const area = () => screen.getByTestId("desk-item-area");
  const line = () => (StyleSheet.flatten(area().props.style) as { borderColor: string }).borderColor;
  expect(line()).toBe("transparent");
  await act(async () => {
    fireEvent(area(), "layout", { nativeEvent: { layout: { height: 100 } } });
    fireEvent(area(), "contentSizeChange", 300, 240);
  });
  expect(line()).not.toBe("transparent");
  await act(async () => void fireEvent.scroll(area(), { nativeEvent: { contentOffset: { y: 140 } } }));
  expect(line()).toBe("transparent");
});

it("sums the workers up in one row, and shows none without a worker", async () => {
  const { mock, id } = await desk(390);
  expect(has("desk-workers-summary")).toBe(false);
  await push(
    mock,
    { type: "child", value: childRow(id, "u1") },
    { type: "child", value: childRow(id, "u2", { state: "ready_for_review" }) },
    { type: "child", value: childRow(id, "u3", { state: "waiting_on_user" }) },
    { type: "child", value: childRow(id, "u4", { state: "done" }) },
  );
  expect(screen.getByTestId("desk-workers-summary").props.accessibilityLabel).toBe("3 workers, 1 waiting for you, 1 ready for review, 1 working");
});

it.each([
  [390, "menu:desk-open-workers"],
  [800, "coordinator-tab-children"],
])("at %i in very little height the workers' row gives its room to the chat, and %s still opens them", async (width, way) => {
  const { mock, id } = await desk(width);
  await push(mock, { type: "child", value: childRow(id, "u1") });
  const height = (h: number) => act(async () => void fireEvent(screen.getByTestId("desk-centre"), "layout", { nativeEvent: { layout: { height: h } } }));
  await height(DESK_WORKERS_MIN_HEIGHT);
  expect(has("desk-workers-summary")).toBe(true);
  await height(DESK_WORKERS_MIN_HEIGHT - 1);
  expect(has("desk-workers-summary")).toBe(false);
  const menu = way.startsWith("menu:");
  if (menu) await press("desk-menu");
  await press(menu ? way.slice(5) : way);
  expect(has("coordinator-children")).toBe(true);
});

it.each([
  ["needs-you-position", "needs", "coordinator-needs-you"],
  ["desk-needs-badge", "needs", "coordinator-needs-you"],
  ["desk-workers-summary", "workers", "coordinator-children"],
  ["menu:desk-open-needs", "needs", "coordinator-needs-you"],
  ["menu:desk-open-board", "board", "coordinator-board"],
  ["menu:desk-open-workers", "workers", "coordinator-children"],
  ["menu:desk-open-queue", "queue", "desk-queue"],
])("on a phone %s opens the view %s; its control and Back both return to the chat", async (from, view, content) => {
  const { mock, id } = await desk(390);
  await two(mock, id);
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "task", value: taskRow(id, "t1") });
  for (const leave of [() => press("desk-view-back"), () => act(async () => back())]) {
    const [menu, item] = from.split(":");
    if (item) await press("desk-menu");
    await press(item ?? menu!);
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id, view } });
    expect(has(content)).toBe(true);
    expect(has("coordinator-chat")).toBe(false);
    await leave();
    expect(has(content)).toBe(false);
    expect(has("coordinator-chat")).toBe(true);
  }
});

it("a second view takes the first one's place, so one Back is the chat", async () => {
  const { mock, id } = await desk(390, { view: "workers" });
  await push(mock, { type: "child", value: childRow(id, "u1", { state: "waiting_on_user", question: "q1" }) }, { type: "question", value: questionRow(id, "q1") });
  await press("child-question-u1");
  expect(routerCalls.replace).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id, view: "needs", question: "q1" } });
  expect(has("question-q1")).toBe(true);
});

it("a worker opened from a view returns to that view", async () => {
  const { mock, id } = await desk(390, { view: "workers" });
  await push(mock, { type: "child", value: childRow(id, "u1") });
  await act(async () => void fireEvent.press(screen.getByLabelText(/^Open .*, working$/)));
  expect(has("child-transcript")).toBe(true);
  await press("child-back");
  expect(has("coordinator-children")).toBe(true);
});

it("an overdue item leads to the Board view on a phone, and to its tab from compact", async () => {
  const overdue = (id: string) => ({ type: "task" as const, value: taskRow(id, "t9", { phase: "review_ship", review_overdue: true, waiting: { cause: "decision" } } as never) });
  const phone = await desk(390);
  await push(phone.mock, overdue(phone.id));
  await press("needs-you-board-t9");
  expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id: phone.id, view: "board" } });
  await screen.unmount();
  const compact = await desk(800);
  await push(compact.mock, overdue(compact.id));
  await press("needs-you-board-t9");
  expect(has("coordinator-board")).toBe(true);
  expect(routerCalls.push).not.toHaveBeenCalled();
});

it("compact names only Needs you and Queue as views; its summary opens the Workers tab, and a tab leaves a view", async () => {
  const { mock, id } = await desk(800, { view: "board" });
  expect(has("coordinator-chat")).toBe(true);
  await two(mock, id);
  await push(mock, { type: "child", value: childRow(id, "u1") });
  await press("desk-menu");
  expect(has("desk-open-board") || has("desk-open-workers")).toBe(false);
  await press("desk-open-queue");
  expect(has("desk-queue")).toBe(true);
  await press("coordinator-tab-chat");
  expect(has("desk-queue")).toBe(false);
  await press("desk-workers-summary");
  expect(has("coordinator-children")).toBe(true);
  expect(has("desk-item-area")).toBe(false);
});

it("the full layout ignores a view", async () => {
  await desk(1440, { view: "needs" });
  expect(has("desk-view-back")).toBe(false);
  expect(has("coordinator-chat")).toBe(true);
});

it("a phone shows the chat whatever tab was remembered, and drops the view on a pick", async () => {
  const { ids, id } = await desk(390, { view: "needs", drawer: "1" });
  await press("coordinator-row-beta");
  expect(routerCalls.replace).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id: ids.beta } });
  expect(id).not.toBe(ids.beta);
  expect(has("desk-view-back")).toBe(false);
});

it("the phone's menu keeps Start, Edit projects and Remove; a viewer keeps the views", async () => {
  mockWindow.width = 390;
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha! });
  await press("desk-menu");
  for (const item of ["desk-open-needs", "coordinator-start", "coordinator-edit", "coordinator-remove"]) expect(has(item)).toBe(true);
  await press("desk-open-queue");
  await act(async () => mock.control.setRole("viewer"));
  await press("desk-menu");
  expect(has("desk-open-board")).toBe(true);
  expect(has("coordinator-edit")).toBe(false);
});

it("leaving the phone layout with the drawer open gives its entry up", async () => {
  const { mock, id } = await desk(390, { drawer: "1" });
  expect(routerCalls.replace).not.toHaveBeenCalled();
  mockWindow.width = 1440;
  await two(mock, id);
  expect(routerCalls.replace).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id } });
});

// 3069 B2 (review round 1): a view of the phone's desk keeps the coordinator's state and details in the bar.
it.each(["needs", "board", "workers", "queue"])("the phone's view %s keeps the state and the details", async (view) => {
  await desk(390, { view });
  expect(screen.getByTestId("desk-view-title")).toBeTruthy();
  expect({ state: has("coordinator-state"), details: has("bar-details") }).toEqual({ state: true, details: true });
});

it("the collapsed view control names the desk view that is shown", async () => {
  await desk(620, { view: "queue" });
  type Node = { props: Record<string, unknown>; parent: Node | null };
  const measured = async (testID: string, width: number) => {
    let node = screen.getByTestId(testID) as unknown as Node | null;
    while (node && !node.props.onLayout) node = node.parent;
    await act(async () => void fireEvent(node as never, "layout", { nativeEvent: { layout: { width, height: 30 } } }));
  };
  await measured("desk-view-title", 200);
  await measured("coordinator-tab-chat", 600);
  expect(screen.getByTestId("bar-views")).toHaveTextContent("Queue");
});
