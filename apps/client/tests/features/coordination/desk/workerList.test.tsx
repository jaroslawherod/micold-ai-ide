// #2989 US2 s4, s5, FR-010: the workers beside the chat, and a worker's session in its place.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { back, routerCalls } from "../../../support/mockRouter";
import { childRow, openDesk, press, PROJECT, push, run, taskRow, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

async function desk(params: Record<string, string> = {}) {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  await openDesk(mock, { id: ids.alpha!, ...params });
  await run(mock, ids.alpha!);
  return { mock, ids, id: ids.alpha! };
}
const section = () => within(screen.getByTestId("desk-workers"));
const rows = () => section().queryAllByTestId(/^desk-worker-u\d$/).map((n) => n.props.testID as string);

it("says when there is no worker", async () => {
  await desk();
  expect(section().getByTestId("desk-workers-empty")).toBeTruthy();
  expect(section().getByTestId("desk-workers-empty")).toHaveTextContent(/No workers yet\..*Give the coordinator a goal/);
});

it("shows title, state and a chip per pull request, those needing the user first, finished folded", async () => {
  const { mock, id } = await desk();
  await push(
    mock,
    { type: "child", value: childRow(id, "u1", { last_activity: 9 }) },
    { type: "child", value: childRow(id, "u2", { state: "ready_for_review", prs: [{ repository: "api", number: 12 }, { repository: "web", number: 3 }] }) },
    { type: "child", value: childRow(id, "u3", { state: "done" }) },
    { type: "task", value: taskRow(id, "t2", { unit: "u2", phase: "implement", title: "Session header" }) },
    { type: "pr", value: { key: `${PROJECT}/api#12`, coordinator: id, project: PROJECT, repository: "api", number: 12, state: "open", ci: "passing", review: "none", units: ["u2"] } as never },
  );
  expect(rows()).toEqual(["desk-worker-u2", "desk-worker-u1"]);
  expect(section().getByText("Session header")).toBeTruthy();
  expect(section().getByTestId("desk-worker-state-u2")).toHaveTextContent(en["child.state.readyForReview"]);
  expect(section().getAllByText(/^#(12 · CI passing|3 · CI unknown)$/)).toHaveLength(2);
  expect(section().getByLabelText("Open Session header, ready for review")).toBeTruthy();
  await press("desk-workers-finished");
  expect(rows()).toHaveLength(3);
});

it("opens a worker in the chat's place, names it in the address, and returns by its control and by Back", async () => {
  const { mock, id } = await desk();
  await push(mock, { type: "child", value: childRow(id, "u1") });
  for (const leave of [() => press("child-back"), () => act(async () => back())]) {
    await press("desk-worker-u1");
    expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id, worker: "u1" } });
    expect(screen.getByTestId("child-transcript")).toHaveTextContent(new RegExp(en["child.noSession"]));
    expect(screen.queryByTestId("coordinator-chat")).toBeNull();
    expect(screen.getByTestId("desk-side")).toBeTruthy();
    await leave();
    expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
  }
});

it("shows the worker its address names; a pick drops it, and another coordinator's is ignored", async () => {
  const { mock, ids, id } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(id, "u1") });
  expect(screen.getByTestId("child-transcript")).toBeTruthy();
  await act(async () => void fireEvent.press(screen.getByTestId("child-back")));
  expect(routerCalls.replace).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id } });
  await press("desk-worker-u1");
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

it("cuts a long title and gives its full text", async () => {
  const { mock, id } = await desk();
  const title = "A very long task title ".repeat(12).trim();
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "task", value: taskRow(id, "t1", { unit: "u1", phase: "implement", title }) });
  expect(section().getByText(title).props.numberOfLines).toBe(1);
  expect(section().getByLabelText(`Open ${title}, working`)).toBeTruthy();
});

// 3069 T007: one level down the bar holds the way back and the worker's name, also after a change of the worker alone.
it("names the shown worker in the bar, following a change of its task", async () => {
  const { mock, id } = await desk({ worker: "u1" });
  await push(mock, { type: "child", value: childRow(id, "u1") }, { type: "task", value: taskRow(id, "t1", { unit: "u1", phase: "implement", title: "First name" }) });
  expect(screen.getByTestId("worker-title")).toHaveTextContent("First name");
  await push(mock, { type: "task", value: taskRow(id, "t1", { unit: "u1", phase: "implement", title: "Second name" }) });
  expect(screen.getByTestId("worker-title")).toHaveTextContent("Second name");
  expect(screen.getByTestId("child-back")).toBeTruthy();
  expect(screen.queryByTestId("coordinator-name")).toBeNull();
});

// #2968 FR-012: a pod that was given back asks nothing of the user.
it("shows a held worker without a pod as on hold, and by what it does once it comes back", async () => {
  const { mock, id } = await desk();
  const rests = (without_pod: object) => ({ type: "child" as const, value: childRow(id, "u1", { pod: { state: "running" as const, without_pod: { since: 1_700_000_000, ...without_pod } } }) });
  await push(mock, { type: "task", value: taskRow(id, "t1", { unit: "u1", hold: { by: { kind: "coordinator" }, since: 1 } }) }, rests({}));
  expect(section().getByTestId("desk-worker-state-u1")).toHaveTextContent(en["child.state.onHold"]);
  await push(mock, rests({ coming_back: "starting" }));
  expect(section().getByTestId("desk-worker-state-u1")).toHaveTextContent(en["child.state.working"]);
});

it("shows a worker of an open task without a pod by what it does, and a kept one as waiting on the user", async () => {
  const { mock, id } = await desk();
  const without_pod = { since: 1_700_000_000 };
  await push(
    mock,
    { type: "child", value: childRow(id, "u1", { last_activity: 9, pod: { state: "running", without_pod } }) },
    { type: "child", value: childRow(id, "u2", { state: "done", pod: { state: "kept", without_pod } }) },
  );
  expect(section().getByTestId("desk-worker-state-u1")).toHaveTextContent(en["child.state.working"]);
  expect(section().getByTestId("desk-worker-state-u2")).toHaveTextContent(en["child.state.waitingOnUser"]);
});
