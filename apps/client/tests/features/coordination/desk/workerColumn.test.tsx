// #3524: what the desk's right column holds on a coordinator (attention only) and on a worker (its steps and
// recent actions), and the same two over the session where there is no column.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { preferences } from "../../../../src/platform/preferences";
import { publishEntries, useFollowed } from "../../../../src/features/sessions/transcript/followed";
import { RECENT_ACTIONS, recentActions } from "../../../../src/features/coordination/desk/WorkerActivity";
import { back, routerCalls } from "../../../support/mockRouter";
import { childRow, openDesk, press, push, questionRow, run, taskRow, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
let mockWidth = 1440;
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: mockWidth, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  mockWidth = 1440;
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ sideHidden: false, wideSideShown: false });
  useFollowed.setState({ bySession: {} });
});

async function desk(params: Record<string, string> = {}) {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  await openDesk(mock, { id: ids.alpha!, ...params });
  await run(mock, ids.alpha!);
  return { mock, ids, id: ids.alpha! };
}
const side = () => within(screen.getByTestId("desk-side"));
const call = (seq: number, id: string, text: string, over: object = {}) => ({ seq, kind: "tool_call", tool_use_id: id, text, ...over }) as never;

it("holds only what needs the user on a coordinator, and says when nothing does", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "task", value: taskRow(id, "t2") });
  expect(side().getByTestId("needs-you-empty")).toHaveTextContent(en["coordinator.page.needsYouEmpty"]);
  expect(screen.queryByTestId("desk-worker-u1")).toBeNull();
  expect(screen.queryByTestId("desk-queue")).toBeNull();
});

it("holds a worker whose pod only the user can decide about, which opens it", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: childRow(id, "u1", { state: "done", pod: { state: "kept", without_pod: { since: 1 } } }) });
  expect(side().queryByTestId("needs-you-empty")).toBeNull();
  expect(side().getByTestId("desk-worker-state-u1")).toHaveTextContent(en["child.state.waitingOnUser"]);
  await press("desk-worker-u1");
  expect(screen.getByTestId("child-transcript")).toBeTruthy();
});

it("holds the worker's steps and actions on a worker, and the coordinator's items again one level up", async () => {
  const { mock, id } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(id, "u1") });
  expect(side().getByTestId("desk-steps-none")).toBeTruthy();
  expect(side().getByTestId("desk-actions-empty")).toHaveTextContent(en["desk.activity.none"]);
  expect(screen.queryByTestId("coordinator-needs-you")).toBeNull();
  expect(screen.queryByTestId("desk-activity-row")).toBeNull();
  await act(async () => void fireEvent.press(screen.getByTestId("child-back")));
  expect(screen.getByTestId("coordinator-needs-you")).toBeTruthy();
});

it("lists the followed transcript's tool calls, newest first, with how each ended", async () => {
  const { mock, id } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(id, "u1", { session: "s-worker" }) });
  await act(async () =>
    publishEntries("s-worker", "live", [call(1, "a", 'Read {"file_path":"README.md"}'), { seq: 2, kind: "tool_result", tool_use_id: "a", text: "ok" } as never, call(3, "b", 'Bash {"command":"mise run check"}')]),
  );
  const rows = side().getAllByTestId(/^desk-action-\d+$/);
  expect(rows.map((r) => r.props.testID)).toEqual(["desk-action-3", "desk-action-1"]);
  expect(rows[0]).toHaveTextContent(/Bash.*Running.*mise run check/);
  expect(rows[1]).toHaveTextContent(/Read.*Done.*README\.md/);
});

it("keeps a subagent's calls out and only the newest", () => {
  const many = Array.from({ length: RECENT_ACTIONS + 5 }, (_, i) => call(i + 1, `c${i}`, "Read x"));
  const out = recentActions([...many, call(99, "sub", "Read y", { parent_tool_use_id: "c0" })]);
  expect(out).toHaveLength(RECENT_ACTIONS);
  expect(out[0]!.seq).toBe(RECENT_ACTIONS + 5);
});

it("opens both over the session from one row where there is no column, and Back returns to the session", async () => {
  mockWidth = 400;
  const { mock, id } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(id, "u1") });
  for (const leave of [() => press("child-back"), () => act(async () => back())]) {
    await press("desk-activity-row");
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id, worker: "u1", view: "activity" } });
    expect(within(screen.getByTestId("desk-activity")).getByTestId("desk-actions")).toBeTruthy();
    expect(screen.queryByTestId("desk-activity-row")).toBeNull();
    await leave();
    expect(screen.queryByTestId("desk-activity")).toBeNull();
    expect(screen.getByTestId("child-transcript")).toBeTruthy();
  }
});

it("opens a worker from the Workers view, names it in the address, and returns by its control and by Back", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: childRow(id, "u1") });
  await press("coordinator-tab-children");
  for (const leave of [() => press("child-back"), () => act(async () => back())]) {
    await press("child-row-u1");
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id, worker: "u1" } });
    expect(screen.getByTestId("child-transcript")).toHaveTextContent(new RegExp(en["child.noSession"]));
    await leave();
    expect(screen.getByTestId("coordinator-children")).toBeTruthy();
  }
});

it("shows the worker its address names; a pick drops it, and another coordinator's is ignored", async () => {
  const { mock, ids, id } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(id, "u1") });
  expect(screen.getByTestId("child-transcript")).toBeTruthy();
  await press("coordinator-row-beta");
  expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id: ids.beta } });
  expect(screen.queryByTestId("child-transcript")).toBeNull();
});

it("ignores a worker of another coordinator that the address names", async () => {
  const { mock, ids } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(ids.beta!, "u1") });
  expect(screen.queryByTestId("child-transcript")).toBeNull();
  expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
});

// 3069 T007: one level down the bar holds the way back and the worker's name, also after a change of the worker alone.
it("names the shown worker in the bar, following a change of its task", async () => {
  const { mock, id } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "task", value: taskRow(id, "t1", { unit: "u1", phase: "implement", title: "First name" }) });
  expect(screen.getByTestId("worker-title")).toHaveTextContent("First name");
  await push(mock, { type: "task", value: taskRow(id, "t1", { unit: "u1", phase: "implement", title: "Second name" }) });
  expect(screen.getByTestId("worker-title")).toHaveTextContent("Second name");
  expect(screen.queryByTestId("coordinator-name")).toBeNull();
});

it("leads from a worker opened on the Board to what waits for the user", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "question", value: questionRow(id, "q1") });
  await press("coordinator-tab-children");
  await press("child-row-u1");
  await press("desk-needs-badge");
  expect(screen.getByTestId("question-q1")).toBeTruthy();
});

it("offers the activity view from its row alone, not from a phone's menu", async () => {
  mockWidth = 400;
  await desk();
  await press("desk-menu");
  expect(screen.getByTestId("desk-open-needs")).toBeTruthy();
  expect(screen.queryByTestId("desk-open-activity")).toBeNull();
});

// #3540: a kept worker is counted where the list shows it.
const kept = (id: string) => childRow(id, "u1", { state: "done", pod: { state: "kept", without_pod: { since: 1 } } });

it("counts a kept worker in the Needs you heading and the coordinator's row", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: kept(id) });
  expect(side().getByTestId("needs-you-count")).toHaveTextContent("1");
  expect(screen.getByTestId("coordinator-row-badge-alpha")).toHaveTextContent("1");
});

it("counts a kept worker in the top bar with the side column hidden, and leads to it", async () => {
  preferences.setState({ sideHidden: true });
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: kept(id) });
  expect(screen.getByTestId("desk-needs-badge")).toHaveAccessibleName(/1/);
  await press("desk-needs-badge");
  expect(screen.getByTestId("needs-you-count")).toHaveTextContent("1");
  await press("desk-worker-u1");
  expect(screen.getByTestId("child-transcript")).toBeTruthy();
});
