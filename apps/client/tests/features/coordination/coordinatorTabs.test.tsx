// #2890: a coordinator's page has Chat, Kanban, Children and Needs you tabs at every width; the board is
// the Kanban tab, with n/limit in each column header and the item's cards; the chosen tab is kept per coordinator.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import type { TaskRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { CoordinatorPage } from "../../../src/features/coordination/CoordinatorPage";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
const width = (value: number) => dims.mockReturnValue({ width: value, height: 900, scale: 1, fontScale: 1 });

const PROJECT = "remote:github.com/acme-org/app";

async function mounted(name = "payments") {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator(name, [PROJECT]);
  const page = () => (
    <SnapshotProvider>
      <CoordinatorPage id={id} onBack={() => {}} />
    </SnapshotProvider>
  );
  const { view, rerender } = renderWithApi(page(), mock);
  await view;
  await act(async () => {});
  const press = (testID: string) => act(async () => void fireEvent.press(screen.getByTestId(testID)));
  const task = (tid: string, phase: TaskRow["phase"], over: Partial<TaskRow> = {}): TaskRow => ({
    id: tid, coordinator: id, title: `Task ${tid}`, project: PROJECT, phase, phase_since: 1_700_000_000, holds_slot: true, position: 0, ...over,
  });
  const push = (...tasks: TaskRow[]) => act(async () => mock.control.pushBatch(tasks.map((value) => ({ kind: "upsert" as const, entity: { type: "task" as const, value } }))));
  // Leaves the page and comes back to coordinator `to`: the page is drawn anew, as by navigating away and back.
  const reopen = async (to = id) => {
    await act(async () => rerender(<SnapshotProvider>{null}</SnapshotProvider>));
    await act(async () => rerender(<SnapshotProvider><CoordinatorPage id={to} onBack={() => {}} /></SnapshotProvider>));
  };
  return { mock, id, press, task, push, reopen };
}

beforeEach(() => {
  window.localStorage.clear();
  localeStore.getState().setLocale("en");
});

describe.each([1280, 400])("the tabs at width %i", (w) => {
  beforeEach(() => width(w));

  it("offers Chat, Kanban, Children and Needs you, with Chat first and shown", async () => {
    await mounted();
    for (const tab of ["chat", "kanban", "children", "inbox"]) expect(screen.getByTestId(`coordinator-tab-${tab}`)).toBeTruthy();
    expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
    expect(screen.queryByTestId("coordinator-board")).toBeNull();
    expect(screen.queryByTestId("children-empty")).toBeNull();
  });

  it("shows one tab's body at a time", async () => {
    const { press } = await mounted();
    await press("coordinator-tab-kanban");
    expect(screen.getByTestId("coordinator-board")).toBeTruthy();
    expect(screen.queryByTestId("coordinator-chat")).toBeNull();
    await press("coordinator-tab-children");
    expect(screen.getByTestId("children-empty")).toBeTruthy();
    expect(screen.queryByTestId("coordinator-board")).toBeNull();
    await press("coordinator-tab-inbox");
    expect(screen.getByTestId("needs-you-empty")).toBeTruthy();
    await press("coordinator-tab-chat");
    expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
  });
});

describe("the Kanban tab", () => {
  beforeEach(() => width(1280));

  it("shows each column's n/limit and the cards, and moves a card by the feed", async () => {
    const { press, task, push } = await mounted();
    await press("coordinator-tab-kanban");
    const board = `board-${PROJECT}`;
    await push(task("a", "plan"), task("b", "implement", { bounces: 2, returning: true, fast_path: true }));
    expect(screen.getByTestId(`${board}-plan-count`)).toHaveTextContent(/^1\/\d+$/);
    expect(screen.getByTestId(`${board}-implement-count`)).toHaveTextContent(/^1\/\d+$/);
    expect(screen.getByTestId("task-title-a")).toHaveTextContent("Task a");
    expect(screen.getByTestId("task-since-a")).toBeTruthy();
    expect(screen.getByTestId("task-bounces-b")).toBeTruthy();
    expect(screen.getByTestId("task-returning-b")).toBeTruthy();
    expect(screen.getByTestId("task-fast-path-b")).toBeTruthy();
    await push(task("a", "ci"));
    expect(screen.getByTestId(`${board}-plan-count`)).toHaveTextContent(/^0\/\d+$/);
    expect(screen.getByTestId(`${board}-ci-count`)).toHaveTextContent(/^1\/\d+$/);
  });
});

describe("the kept tab", () => {
  beforeEach(() => width(1280));

  it("reopens the tab last chosen for this coordinator; another coordinator opens on Chat", async () => {
    const { mock, id, press, reopen } = await mounted();
    const { id: other } = await mock.api.orchestrator.createCoordinator("search", [PROJECT]);
    await press("coordinator-tab-kanban");
    expect(window.localStorage.getItem(coordinatorTabKey(id))).toBe("kanban");
    await reopen();
    expect(screen.getByTestId("coordinator-board")).toBeTruthy();
    await reopen(other);
    expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
    expect(screen.queryByTestId("coordinator-board")).toBeNull();
  });

  it("reads an unknown stored value as Chat", async () => {
    const { id, reopen } = await mounted();
    window.localStorage.setItem(coordinatorTabKey(id), "nonsense");
    await reopen();
    expect(screen.getByTestId("coordinator-chat")).toBeTruthy();
  });
});
