// #2989 US1 s5, s6, FR-004, FR-005, FR-012: the desk's coordinator list, in the drawer and the rail.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import type { ChildRow, QuestionRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { triage } from "../../../../src/features/platform/overview/triage";
import { localeStore } from "../../../../src/i18n/localeStore";
import { preferences } from "../../../../src/platform/preferences";
import { routerCalls } from "../../../support/mockRouter";
import { openDesk, press, PROJECT, setRuntime, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
const mockWindow = { width: 1440, height: 900, scale: 1, fontScale: 1 };
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => mockWindow }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ drawerCollapsed: false });
  mockWindow.width = 1440;
});

const child = (coordinator: string, unit: string, state: ChildRow["state"]): ChildRow => ({ unit, coordinator, project: PROJECT, workspace: ["api"], state, last_activity: 1, prs: [], ready_to_close: false });
const question = (coordinator: string): QuestionRow => ({
  request_id: "q1", coordinator, asker_session: "w1", subject: "Which base?", body: "", options: [], created_at: 1, escalated: true, status: "pending",
});

async function two() {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  await openDesk(mock, { id: ids.alpha! });
  await setRuntime(mock, ids.beta!, { state: "failed", attempts: 3, cause: "lost" });
  await act(async () =>
    mock.control.pushBatch([
      { kind: "upsert", entity: { type: "child", value: child(ids.beta!, "u1", "working") } },
      { kind: "upsert", entity: { type: "child", value: child(ids.beta!, "u2", "done") } },
      { kind: "upsert", entity: { type: "question", value: question(ids.beta!) } },
    ]),
  );
  return { mock, ids };
}

it("shows name, state in words, unfinished workers and the badge, and marks the selected row", async () => {
  await two();
  expect(within(screen.getByTestId("coordinator-list")).getAllByTestId(/^coordinator-row-(alpha|beta)$/)).toHaveLength(2);
  const beta = screen.getByTestId("coordinator-row-beta");
  expect(within(beta).getByTestId("coordinator-row-state-beta")).toHaveTextContent("failed");
  expect(within(beta).getByText("1 worker")).toBeTruthy();
  expect(screen.getByTestId("coordinator-row-badge-beta")).toHaveTextContent("1");
  expect(beta.props.accessibilityLabel).toBe("beta, failed, 1 worker, 1 item needs you");
  expect(screen.queryByTestId("coordinator-row-badge-alpha")).toBeNull();
  expect(screen.getByTestId("coordinator-row-alpha")).toBeSelected();
  expect(beta).not.toBeSelected();
});

it("a pick opens the desk on that coordinator, as an entry of its own", async () => {
  const { ids } = await two();
  await press("coordinator-row-beta");
  expect(routerCalls.push).toHaveBeenCalledWith({ pathname: "/coordinator", params: { id: ids.beta } });
  expect(screen.getByTestId("coordinator-row-beta")).toBeSelected();
});

it("cuts long names with the full text in a tooltip, in the list and the header", async () => {
  const long = "a coordinator whose name is much longer than its row";
  const { mock, ids } = await withCoordinators(long);
  await openDesk(mock, { id: ids[long]! });
  const list = within(screen.getByTestId("coordinator-list"));
  expect(list.getByText(long).props.numberOfLines).toBe(1);
  await act(async () => void fireEvent(screen.getByTestId(`coordinator-row-${long}`), "hoverIn"));
  expect(screen.getByTestId("tooltip")).toHaveTextContent(long);
  const header = within(screen.getByTestId("desk-header"));
  expect(header.getByText(long).props.numberOfLines).toBe(1);
  expect(header.getByTestId("coordinator-projects").props.numberOfLines).toBe(1);
});

it("creates a coordinator and selects it, also before the snapshot lists it", async () => {
  const { mock } = await withCoordinators("alpha");
  await openDesk(mock, { id: "coord-1" });
  // The created row's answer comes before the feed's change.
  jest.spyOn(mock.api.orchestrator, "createCoordinator").mockResolvedValue({ id: "coord-9", name: "gamma", projects: [PROJECT] });
  await press("new-coordinator-action");
  await waitFor(() => expect(screen.getByRole("checkbox")).toBeTruthy());
  await act(async () => void fireEvent.changeText(screen.getByLabelText("Name"), "gamma"));
  await act(async () => void fireEvent.press(screen.getByRole("checkbox")));
  await press("new-coordinator-submit");
  expect(screen.queryByTestId("new-coordinator-dialog")).toBeNull();
  expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id: "coord-9" } });
  expect(routerCalls.replace).not.toHaveBeenCalled();
  expect(screen.getByTestId("desk-loading")).toBeTruthy();
  await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "coordinator", value: { id: "coord-9", name: "gamma", projects: [PROJECT], runtime: { state: "not_started", attempts: 0 } } } }));
  expect(within(screen.getByTestId("desk-header")).getByText("gamma")).toBeTruthy();
});

it("offers no New coordinator to a viewer", async () => {
  const { mock } = await two();
  await act(async () => mock.control.setRole("viewer"));
  expect(screen.queryByTestId("new-coordinator-action")).toBeNull();
  expect(screen.getByTestId("coordinator-row-beta")).toBeTruthy();
});

it("collapsed to the rail, keeps the coordinators, New coordinator and All sessions", async () => {
  const { ids } = await two();
  await act(async () => preferences.setState({ drawerCollapsed: true }));
  expect(screen.getByTestId("new-coordinator-action")).toBeTruthy();
  expect(screen.getByTestId(`rail-destination-${ids.alpha}`).props["aria-current"]).toBe("page");
  expect(screen.getByTestId(`rail-destination-${ids.beta}`).props.accessibilityLabel).toBe("beta, 1 item needs you");
  await press("rail-destination-all-sessions");
  expect(routerCalls.push).toHaveBeenCalledWith("/sessions");
});

describe("All sessions", () => {
  it("shows the Overview's numbers and opens /sessions", async () => {
    const mock = createMockApi();
    await openDesk(mock, {});
    const snapshot = await mock.api.orchestrator.getSnapshot();
    const waiting = triage(snapshot, { kind: "connected" }, undefined).counts["needs-you"];
    expect(waiting).toBeGreaterThan(0);
    const entry = screen.getByTestId("all-sessions-entry");
    expect(entry).toHaveTextContent(new RegExp(`${snapshot.sessions.length} sessions · ${waiting} wait`));
    await press("all-sessions-entry");
    expect(routerCalls.push).toHaveBeenCalledWith("/sessions");
  });

  it("with no sessions says zero and no waiting line", async () => {
    const mock = createMockApi();
    const snapshot = await mock.api.orchestrator.getSnapshot();
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockResolvedValue({ ...snapshot, sessions: [] });
    await openDesk(mock, {});
    expect(screen.getByTestId("all-sessions-entry")).toHaveTextContent(/0 sessions$/);
  });
});

// #3030 US3: what waits elsewhere, on the rail and on the phone's menu button.
describe("what waits", () => {
  it("counts the waiting sessions on the rail's All sessions", async () => {
    preferences.setState({ drawerCollapsed: true });
    const mock = createMockApi();
    await openDesk(mock, {});
    const waiting = triage(await mock.api.orchestrator.getSnapshot(), { kind: "connected" }, undefined).counts["needs-you"];
    expect(screen.getByTestId("rail-badge-all-sessions")).toHaveTextContent(String(waiting));
    expect(screen.getByTestId("rail-destination-all-sessions").props.accessibilityLabel).toBe(`All sessions, ${waiting} wait for you`);
  });

  it("marks the phone's menu button for another coordinator's item or a waiting session, not for the selected one's", async () => {
    mockWindow.width = 390;
    const { mock, ids } = await withCoordinators("alpha", "beta");
    const snapshot = await mock.api.orchestrator.getSnapshot();
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockResolvedValue({ ...snapshot, sessions: [] });
    await openDesk(mock, { id: ids.alpha! });
    const marked = () => screen.queryByTestId("nav-toggle-mark", { includeHiddenElements: true }) !== null;
    const name = () => screen.getByTestId("nav-toggle").props.accessibilityLabel;
    const push = (value: QuestionRow) => act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "question", value } }));
    expect(marked()).toBe(false);
    expect(name()).toBe("Open navigation");
    await push({ ...question(ids.alpha!), request_id: "own" });
    expect(marked()).toBe(false);
    await push(question(ids.beta!));
    expect(marked()).toBe(true);
    expect(name()).toBe("Open navigation, something waits for you");
    await push({ ...question(ids.beta!), status: "answered", answered_by: { kind: "coordinator" }, answer: "main" });
    expect(marked()).toBe(false);
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...snapshot.sessions[0]!, state: "waiting" } } }));
    expect(marked()).toBe(true);
  });
});
