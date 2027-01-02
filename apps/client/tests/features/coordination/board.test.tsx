// #2814 US2 (T009): the board of a coordinator's page from the mock's feed: columns with `n/limit`,
// paused items as a second number, marks and causes in words, the items of another coordinator, the
// moves of TODO, the plan, a phone's phase selector; a viewer reads.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { StyleSheet } from "react-native";
import { ApiError } from "@micold/protocol";
import type { ActionView, BlockCause, FirstLacks, FirstRoom, FlowRefusal, FlowUnread, MissingItem, Snapshot, StepState, StepView, TaskPhase, TaskRow, TokenReason, WaitCause } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { BLOCK_KEY, boardOf, boardProjects, LACKS_KEY, mayDecide, mayRetry, movesOf, OUTSIDE_KEY, PHASE_KEY, reachedCap, stillShort, WAIT_KEY } from "../../../src/features/coordination/board";
import { Desk } from "../../../src/features/coordination/desk/Desk";
import { back, loadPage } from "../../support/mockRouter";
import { BOARD_COLUMN_MIN_WIDTH } from "../../../src/theme/layout";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import en from "../../../src/i18n/en.json";
import pl from "../../../src/i18n/pl.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { DAEMON_AUTHOR_DOCS_URL, FLOW_MISTAKES_DOCS_URL, FLOW_START_DOCS_URL } from "../../../src/platform/docs";
import { openProjectSettings } from "../../../src/features/workspaces/openProjectSettings";
import { openExternalLink } from "../../../src/platform/openLink";
import { renderWithApi } from "../../support/renderWithApi";
import { openTaskMenu, pressThroughMenu } from "../../support/taskMenu";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

jest.mock("../../../src/features/workspaces/openProjectSettings", () => ({ openProjectSettings: jest.fn() }));
jest.mock("../../../src/platform/openLink", () => ({ openExternalLink: jest.fn() }));

jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
const width = (value: number) => dims.mockReturnValue({ width: value, height: 900, scale: 1, fontScale: 1 });

const PROJECT = "remote:github.com/acme-org/app";
const BOARD = `board-${PROJECT}`;

const row = (id: string, phase: TaskPhase, position: number, over: Partial<TaskRow> = {}): TaskRow => ({
  id,
  coordinator: "c1",
  title: `Task ${id}`,
  project: PROJECT,
  phase,
  phase_since: 1_700_000_000 + position,
  holds_slot: !["done", "failed", "cancelled", "rejected"].includes(phase),
  position,
  ...over,
});

const LIMITS = { plan: 3, implement: 2, ci: 6, review_ship: 10 };
const snap = (tasks: TaskRow[], limits = LIMITS, cap = 8): Snapshot => ({
  seq: 0,
  daemons: [],
  projects: [],
  locations: [],
  sessions: [],
  tasks,
  projectBoards: [
    { project: PROJECT, limits, rules: { max_ci_bounces: 3, return_overflow: 1, review_reminder_hours: 24, fast_path_label: "fast-path", no_checks_green: false, auto_start: false, max_waiting_in_plan: 1 }, own: {}, global_cap: cap, require_approval: true},
  ],
});

describe("boardOf (#2814 FR-050)", () => {
  const column = (s: Snapshot, id: string) => boardOf(s, PROJECT, "c1").find((c) => c.id === id)!;

  it("counts by slot, with the items paused for their dependency as a second number", () => {
    const s = snap([row("a", "ci", 0), row("b", "ci", 1, { holds_slot: false, after: "a", waiting: { cause: "dependency" } })], { ...LIMITS, ci: 1 });
    expect(column(s, "ci")).toMatchObject({ count: 1, limit: 1, paused: 1, mark: "full" });
  });

  it("marks a full and an over-full column, and neither TODO nor DONE", () => {
    const three = [row("a", "implement", 0), row("b", "implement", 1), row("c", "implement", 2)];
    expect(column(snap(three.slice(0, 1)), "implement").mark).toBeUndefined();
    expect(column(snap(three.slice(0, 2)), "implement").mark).toBe("full");
    expect(column(snap(three), "implement").mark).toBe("over");
    const many = Array.from({ length: 20 }, (_, i) => [row(`t${i}`, "todo", i), row(`d${i}`, "done", i)]).flat();
    for (const id of ["todo", "done"]) expect(column(snap(many), id)).toEqual(expect.objectContaining({ count: 20, paused: 0 }));
    expect(column(snap(many), "todo")).not.toHaveProperty("limit");
  });

  it("puts every ending in DONE, newest first, and the coordinator's own items first in TODO", () => {
    const s = snap([
      row("x", "todo", 0, { coordinator: "c0" }),
      row("t2", "todo", 5),
      row("t1", "todo", 4),
      row("e1", "failed", 1),
      row("e2", "rejected", 2),
      row("e3", "cancelled", 3),
      row("other", "todo", 0, { project: "p2" }),
    ]);
    expect(column(s, "done").items.map((t) => t.id)).toEqual(["e3", "e2", "e1"]);
    expect(column(s, "todo").items.map((t) => t.id)).toEqual(["t1", "t2", "x"]);
  });

  it("shows a count without a limit until the project's board is known", () => {
    const s = snap([row("a", "plan", 0)]);
    expect(boardOf({ ...s, projectBoards: [] }, PROJECT, "c1")[1]).toEqual({ id: "plan", items: [expect.anything()], count: 1, paused: 0, released: 0, onHold: 0 });
  });

  it("counts released items apart from the paused ones, and only in a phase (#2904 FR-006)", () => {
    const gone = { holds_slot: false, slot_released: true };
    const s = snap([row("a", "ci", 0, gone), row("b", "ci", 1, { holds_slot: false }), row("c", "ci", 2), row("d", "done", 3)]);
    expect(column(s, "ci")).toMatchObject({ count: 1, paused: 1, released: 1, onHold: 0 });
    for (const id of ["todo", "done"]) expect(column(s, id)).toMatchObject({ paused: 0, released: 0 });
  });

  it("shows a board for a project that left the selection while it holds an unended item", () => {
    const s = snap([row("a", "todo", 0, { project: "p2" }), row("b", "done", 1, { project: "p3" }), row("c", "todo", 0, { project: "p4", coordinator: "c2" })]);
    expect(boardProjects(s, "c1", [PROJECT])).toEqual([PROJECT, "p2"]);
  });

  it("names the global cap once it is reached, counting PLAN and IMPLEMENT of all projects", () => {
    const tasks = [row("a", "plan", 0), row("b", "implement", 1, { project: "p2", coordinator: "c2" }), row("c", "ci", 2)];
    const at = (cap: number) => {
      const s = snap(tasks, LIMITS, cap);
      return reachedCap(s, s.projectBoards![0]);
    };
    expect(at(3)).toBeNull();
    expect(at(2)).toEqual({ count: 2, limit: 2 });
  });

  it("moves among the waiting items of the project, with the queue's own positions", () => {
    const s = snap([row("a", "todo", 0), row("p", "plan", 1), row("q", "todo", 2, { project: "p2" }), row("b", "todo", 3), row("d", "done", 4)]);
    const of = (id: string) => movesOf(s, s.tasks!.find((t) => t.id === id)!);
    expect(of("a")).toEqual({ down: 3 });
    expect(of("b")).toEqual({ up: 0 });
    expect(of("q")).toEqual({});
  });
});

async function mounted() {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
  const { id: second } = await mock.api.orchestrator.createCoordinator("search", [PROJECT]);
  // The board is the Kanban tab: open there (the tab is kept per coordinator, #2890).
  window.localStorage.setItem(coordinatorTabKey(id), "kanban");
  loadPage({ id }, "/coordinator");
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const task = (tid: string, phase: TaskPhase, position: number, over: Partial<TaskRow> = {}) => row(tid, phase, position, { coordinator: id, ...over });
  const push = async (...tasks: TaskRow[]) => {
    await act(async () => {
      mock.control.pushBatch(tasks.map((value) => ({ kind: "upsert" as const, entity: { type: "task" as const, value } })));
    });
  };
  const press = pressThroughMenu;
  return { mock, id, second, task, push, press };
}

const inColumn = (phase: string) => within(screen.getByTestId(`${BOARD}-${phase}`));

describe("the board pane (#2814 US2)", () => {
  beforeEach(() => {
    width(1280);
    localeStore.getState().setLocale("en");
  });

  it("shows the empty state, then n/limit with a mark in words", async () => {
    const { task, push } = await mounted();
    expect(screen.getByTestId(`${BOARD}-empty`)).toHaveTextContent(/The coordinator has queued nothing in this project\..*Give the coordinator a goal in the chat and it queues the work\./);
    await push(task("a", "implement", 0), task("b", "implement", 1), task("c", "todo", 2));
    expect(screen.queryByTestId(`${BOARD}-empty`)).toBeNull();
    expect(screen.getByTestId(`${BOARD}-implement-count`)).toHaveTextContent("2/2");
    expect(screen.getByTestId(`${BOARD}-implement-mark`)).toHaveTextContent(/Full$/);
    expect(screen.getByTestId(`${BOARD}-todo-count`)).toHaveTextContent("1");
    expect(screen.queryByTestId(`${BOARD}-plan-mark`)).toBeNull();
    // A pushed change moves the item: nothing is read again.
    await push(task("a", "ci", 0));
    expect(inColumn("ci").getByTestId("task-a")).toBeTruthy();
    expect(screen.getByTestId(`${BOARD}-implement-count`)).toHaveTextContent("1/2");
  });

  it("shows new limits from the feed, and a column over them", async () => {
    const { mock, task, push } = await mounted();
    await push(task("a", "implement", 0), task("b", "implement", 1));
    await act(async () => void (await mock.api.orchestrator.updateProject(PROJECT, { kanban: { limits: { implement: 1 } } })));
    expect(screen.getByTestId(`${BOARD}-implement-count`)).toHaveTextContent("2/1");
    expect(screen.getByTestId(`${BOARD}-implement-mark`)).toHaveTextContent(/Over the limit$/);
  });

  it("counts paused items beside the slots and says what they wait for", async () => {
    const { task, push } = await mounted();
    await push(
      task("a", "ci", 0, { waiting: { cause: "checks" } }),
      task("b", "ci", 1, { after: "a", holds_slot: false, waiting: { cause: "dependency" } }),
      task("c", "plan", 2, { waiting: { cause: "phase", phase: "implement" } }),
      task("d", "todo", 3, { after: "a", waiting: { cause: "dependency" } }),
    );
    expect(screen.getByTestId(`${BOARD}-ci-count`)).toHaveTextContent("1/6");
    expect(screen.getByTestId(`${BOARD}-ci-paused`)).toHaveTextContent("1 paused");
    expect(screen.getByTestId("task-wait-b")).toHaveTextContent(/Paused: waits for Task a$/);
    expect(screen.getByTestId("task-wait-c")).toHaveTextContent(/Paused: waits for a free place in Implement$/);
    expect(screen.getByTestId("task-wait-d")).toHaveTextContent(/Waits for: Task a$/);
  });

  it("names the other coordinator of an item and offers no action on it", async () => {
    const { second, task, push } = await mounted();
    await push(task("a", "todo", 0), task("b", "todo", 0, { coordinator: second }));
    expect(screen.getByTestId("task-coordinator-b")).toHaveTextContent("Coordinator: search");
    expect(screen.queryByTestId("task-coordinator-a")).toBeNull();
    await openTaskMenu("a");
    await openTaskMenu("b");
    expect(screen.getByTestId("task-cancel-a")).toBeTruthy();
    expect(screen.queryByTestId("task-cancel-b")).toBeNull();
  });

  it("moves and cancels in TODO only; nothing starts", async () => {
    const { mock, id, task, push, press } = await mounted();
    await push(task("a", "todo", 0), task("b", "todo", 1), task("c", "todo", 2), task("r", "plan", 3));
    await openTaskMenu("r");
    await openTaskMenu("a");
    await openTaskMenu("c");
    expect(screen.queryByTestId("task-up-r")).toBeNull();
    expect(screen.getByTestId("task-up-a")).toBeDisabled();
    expect(screen.getByTestId("task-down-c")).toBeDisabled();
    await press("task-down-a");
    const queue = async () => (await mock.api.orchestrator.listQueue(id)).sort((x, y) => x.position - y.position);
    expect((await queue()).map((t) => t.id)).toEqual(["b", "a", "c", "r"]);
    await press("task-up-c");
    expect((await queue()).map((t) => t.id)).toEqual(["b", "c", "a", "r"]);
    await press("task-cancel-c");
    expect((await queue()).filter((t) => t.phase !== "todo").map((t) => [t.id, t.phase])).toEqual([
      ["c", "cancelled"],
      ["r", "plan"],
    ]);
    // The ending is in the folded DONE column.
    expect(screen.queryByTestId("task-c")).toBeNull();
    await act(async () => void fireEvent.press(screen.getByLabelText("Show Done")));
    expect(screen.getByTestId("task-ending-c")).toHaveTextContent("Cancelled");
  });

  it("shows the issue, the pull request, the fast path and an unposted plan, and reads the plan", async () => {
    const { mock, id, task, push, press } = await mounted();
    mock.control.setTaskPlan("a", { body: "Read the parser, then change it.", recordedAt: 7 });
    await push(task("a", "ci", 0, { unit: "u1", fast_path: true, issue: { repository: "app", number: 7 }, plan: { recorded_at: 7, posted: false, post_error: "no_access" } }));
    await act(async () => {
      mock.control.pushBatch([
        { kind: "upsert", entity: { type: "pr", value: { key: `${PROJECT}/app#9`, coordinator: id, project: PROJECT, repository: "app", number: 9, state: "open", ci: "pending", review: "none", units: ["u1"] } } },
      ]);
    });
    expect(screen.getByTestId("task-issue-a")).toHaveTextContent("Issue app #7");
    expect(screen.getByTestId("task-fast-path-a")).toHaveTextContent(/Fast path: no plan needed$/);
    expect(screen.getByTestId("task-plan-unposted-a")).toBeTruthy();
    expect(screen.getByTestId("task-pr-a-9")).toBeTruthy();
    await press("task-plan-a");
    expect(screen.getByTestId("task-plan-body")).toHaveTextContent("Read the parser, then change it.");
  });

  it("shows a handoff's changes and what is left on the card, and a missing report (#3159)", async () => {
    const { task, push } = await mounted();
    await push(
      task("a", "handoff", 0, { handoff: { prs_merged: true, changes_needed: ["Fix the docs"], issue: "open", remaining: ["Second milestone"] } }),
      task("b", "done", 1, { handoff_missing: true }),
    );
    expect(screen.getByTestId("task-handoff-a")).toBeTruthy();
    expect(screen.getByTestId("task-handoff-change-a-0")).toHaveTextContent(/Fix the docs$/);
    expect(screen.getByTestId("task-handoff-left-a-0")).toHaveTextContent(/Second milestone$/);
    await act(async () => void fireEvent.press(screen.getByLabelText("Show Done")));
    expect(screen.getByTestId("task-handoff-missing-b")).toBeTruthy();
  });

  // M2 review A4: the chip says the number, the state and CI; the repository is named where it differs.
  it.each([
    ["one repository", ["app"], false],
    ["two repositories", ["app", "web"], true],
  ])("shortens a card's pull request chips, naming the repository for %s", async (_name, repositories, named) => {
    const { mock, id, task, push } = await mounted();
    await push(task("a", "ci", 0, { unit: "u1" }));
    await act(async () => {
      mock.control.pushBatch(
        repositories.map((repository, at) => ({ kind: "upsert" as const, entity: { type: "pr" as const, value: { key: `${PROJECT}/${repository}#${9 + at}`, coordinator: id, project: PROJECT, repository, number: 9 + at, state: "open" as const, ci: "pending" as const, review: "none" as const, units: ["u1"] } } })),
      );
    });
    expect(screen.getByTestId("task-pr-a-9")).toHaveTextContent("#9 · open · CI pending", { exact: true });
    expect(screen.queryByTestId("task-pr-repo-a-9") !== null).toBe(named);
    if (named) expect(screen.getByTestId("task-pr-repo-a-10")).toHaveTextContent("web");
  });

  it("opens the worker's transcript", async () => {
    const { mock, id, task, push, press } = await mounted();
    await push(task("a", "plan", 0, { unit: "u1", session: "s1" }));
    await act(async () => {
      mock.control.pushBatch([{ kind: "upsert", entity: { type: "child", value: { unit: "u1", coordinator: id, project: PROJECT, session: "s1", state: "working", last_activity: 1, prs: [], ready_to_close: false, workspace: [] } } }]);
    });
    await press("task-open-a");
    expect(screen.getByTestId("child-transcript")).toBeTruthy();
  });

  it("bounds the worker's transcript by the page so its chat scrolls (#2916)", async () => {
    const { mock, id, task, push, press } = await mounted();
    await push(task("a", "plan", 0, { unit: "u1", session: "s1" }));
    await act(async () => {
      mock.control.pushBatch([{ kind: "upsert", entity: { type: "child", value: { unit: "u1", coordinator: id, project: PROJECT, session: "s1", state: "working", last_activity: 1, prs: [], ready_to_close: false, workspace: [] } } }]);
    });
    await press("task-open-a");
    const style = StyleSheet.flatten(screen.getByTestId("child-transcript").props.style);
    expect(style.flex).toBe(1);
    expect(style.minHeight).toBe(0);
  });

  const worker = (mock: Awaited<ReturnType<typeof mounted>>["mock"], coordinator: string, session: string | null) =>
    act(async () => {
      mock.control.pushBatch([{ kind: "upsert", entity: { type: "child", value: { unit: "u1", coordinator, project: PROJECT, session, state: "working", last_activity: 1, prs: [], ready_to_close: false, workspace: [] } } }]);
    });

  it("links a task's name to its worker's session, and Back returns to the board", async () => {
    const { mock, id, task, push } = await mounted();
    await push(task("a", "plan", 0, { unit: "u1" }));
    await worker(mock, id, "s1");
    const link = screen.getByRole("link", { name: "Task a" });
    expect(link).toBe(screen.getByTestId("task-title-a"));
    expect(link.props.href).toBe(`/coordinator?id=${id}&worker=u1`);
    await act(async () => void fireEvent.press(link));
    expect(screen.getByTestId("child-transcript")).toBeTruthy();
    await act(async () => back());
    expect(screen.queryByTestId("child-transcript")).toBeNull();
    expect(screen.getByTestId("task-a")).toBeTruthy();
  });

  it("opens another coordinator's worker on that coordinator's desk", async () => {
    const { mock, second, task, push } = await mounted();
    await push(task("a", "plan", 0, { unit: "u1", coordinator: second }));
    await worker(mock, second, "s1");
    await act(async () => void fireEvent.press(screen.getByRole("link", { name: "Task a" })));
    expect(screen.getByTestId("child-transcript")).toBeTruthy();
    await act(async () => back());
    expect(screen.getByTestId("task-a")).toBeTruthy();
  });

  it("keeps the name of a task without a worker plain text", async () => {
    const { mock, id, task, push } = await mounted();
    // Never started, its worker gone, and one whose session has not started yet.
    await push(task("a", "todo", 0), task("b", "plan", 1, { unit: "gone" }), task("c", "plan", 2, { unit: "u1" }));
    await worker(mock, id, null);
    for (const t of ["a", "b", "c"]) {
      expect(screen.getByTestId(`task-title-${t}`)).toHaveTextContent(`Task ${t}`);
      expect(screen.queryByRole("link", { name: `Task ${t}` })).toBeNull();
    }
  });

  it("tells a viewer of an empty board what shows there, and asks nothing of them (#3547)", async () => {
    const { mock } = await mounted();
    await act(async () => mock.control.setRole("viewer"));
    const empty = screen.getByTestId(`${BOARD}-empty`);
    expect(empty).toHaveTextContent(/Work shows here once the coordinator queues it\./);
    expect(empty).not.toHaveTextContent(/Give the coordinator/);
  });

  it("offers a viewer the board and no action", async () => {
    const { mock, task, push } = await mounted();
    await act(async () => mock.control.setRole("viewer"));
    await push(task("a", "todo", 0));
    expect(screen.getByTestId("task-a")).toBeTruthy();
    await openTaskMenu("a");
    for (const action of ["up", "down", "cancel"]) expect(screen.queryByTestId(`task-${action}-a`)).toBeNull();
    await push(task("b", "implement", 1, { after: "a", blocks: [{ cause: "dependency" }] }));
    expect(screen.getByTestId("task-block-b-dependency")).toBeTruthy();
    await openTaskMenu("b");
    expect(screen.queryByTestId("task-dependency-b")).toBeNull();
  });

  it("shows how often the checks sent an item back, that it returns, and a parked worker (#2814 US3)", async () => {
    const { task, push } = await mounted();
    await push(task("a", "ci", 0, { bounces: 1, returning: true, parked: true, waiting: { cause: "phase", phase: "implement" } }), task("b", "implement", 1));
    expect(screen.getByTestId("task-bounces-a")).toHaveTextContent(/Sent back by failed checks: 1\/3$/);
    expect(screen.getByTestId("task-returning-a")).toHaveTextContent(/Returning$/);
    expect(screen.getByTestId("task-wait-a")).toHaveTextContent(/Paused: waits for a free place in Implement$/);
    expect(screen.getByTestId("task-parked-a")).toHaveTextContent(/Its worker is parked until the task needs it$/);
    for (const mark of ["bounces", "returning", "parked"]) expect(screen.queryByTestId(`task-${mark}-b`)).toBeNull();
  });

  it("removes the dependency of a task that is BLOCKED by it, in any phase, and of no other (#2814 FR-053)", async () => {
    const { mock, id, second, task, push, press } = await mounted();
    const blocked = { after: "x", blocks: [{ cause: "dependency" as const }] };
    await push(
      task("x", "failed", 0),
      task("a", "todo", 1, blocked),
      task("b", "ci", 2, blocked),
      task("c", "todo", 3, { after: "a", waiting: { cause: "dependency" } }),
      task("d", "implement", 4, { blocks: [{ cause: "worker_failed" }] }),
      task("e", "todo", 0, { ...blocked, coordinator: second }),
    );
    for (const other of ["c", "d", "e"]) await openTaskMenu(other);
    for (const other of ["c", "d", "e"]) expect(screen.queryByTestId(`task-dependency-${other}`)).toBeNull();
    await openTaskMenu("b");
    expect(screen.getByTestId("task-dependency-b")).toHaveTextContent("Remove dependency");
    await press("task-dependency-b");
    expect(screen.queryByTestId("task-block-b-dependency")).toBeNull();
    expect(screen.queryByTestId("task-dependency-b")).toBeNull();
    const b = (await mock.api.orchestrator.listQueue(id)).find((t) => t.id === "b")!;
    expect(b).not.toHaveProperty("after");
    expect(b.phase).toBe("ci");
    await openTaskMenu("a");
    expect(screen.getByTestId("task-dependency-a")).toBeTruthy();
  });

  it("says in words that a dependency is no longer in the way", async () => {
    const { mock, task, push, press } = await mounted();
    await push(task("a", "ci", 0, { after: "x", blocks: [{ cause: "dependency" }] }));
    jest.spyOn(mock.api.orchestrator, "removeTaskDependency").mockRejectedValue(new ApiError("refused", "not_blocked"));
    await press("task-dependency-a");
    expect(screen.getByTestId("task-failure-a")).toHaveTextContent("The task it comes after no longer blocks this one.");
  });

  it("shares the width among its columns, down to a smallest one (3069 FR-204)", async () => {
    const { task, push } = await mounted();
    await push(task("a", "todo", 0));
    for (const column of ["todo", "plan", "implement", "ci", "review_ship", "handoff", "done"]) {
      const style = StyleSheet.flatten(screen.getByTestId(`${BOARD}-${column}`).props.style);
      expect(style).toMatchObject({ flexGrow: 1, flexBasis: 0, minWidth: BOARD_COLUMN_MIN_WIDTH });
      expect(style.width).toBeUndefined();
    }
  });

  it("keeps every action of a card in its one menu, and the states on the card (3069 FR-205)", async () => {
    const { task, push } = await mounted();
    await push(task("a", "todo", 0, { blocks: [{ cause: "dependency" }] }), task("b", "todo", 1));
    expect(screen.getByTestId("task-menu-a").props.accessibilityLabel).toBe("Actions for Task a");
    expect(screen.queryByTestId("task-cancel-a")).toBeNull();
    expect(screen.getByTestId("task-block-a-dependency")).toBeTruthy();
    await openTaskMenu("a");
    for (const name of ["up", "down", "cancel", "dependency", "hold", "first"]) expect(screen.getByTestId(`task-${name}-a`)).toBeTruthy();
    await openTaskMenu("b");
    expect(screen.getByTestId("task-up-b")).toHaveTextContent("Move up");
  });

  it("shows one column at a time on a phone, behind a selector with the counts", async () => {
    width(400);
    const { task, push, press } = await mounted();
    await press("desk-menu");
    await press("desk-open-board");
    await push(task("a", "todo", 0), task("b", "ci", 1));
    expect(screen.getByTestId("task-a")).toBeTruthy();
    expect(screen.queryByTestId("task-b")).toBeNull();
    expect(screen.getByTestId(`${BOARD}-show-ci`)).toHaveTextContent("CI 1/6");
    await press(`${BOARD}-show-ci`);
    expect(screen.getByTestId("task-b")).toBeTruthy();
    expect(screen.queryByTestId("task-a")).toBeNull();
  });
});

describe("a start refused for the project's access (#2816 FR-018)", () => {
  // Typed as a complete record: a new reason of the wire does not compile without a line here.
  const reasons: Record<TokenReason, { en: RegExp; pl: RegExp }> = {
    none: { en: /app: the project has no GitHub token/, pl: /app: projekt nie ma tokenu GitHub/ },
    unsaved: { en: /app: the GitHub token org, own has no saved value/, pl: /app: token GitHub org, own nie ma zapisanej/ },
    ambiguous: { en: /app: several GitHub tokens match \(org, own\)/, pl: /app: pasuje kilka tokenów GitHub \(org, own\)/ },
    rejected: { en: /app: GitHub rejects the token org, own/, pl: /app: GitHub odrzuca token org, own/ },
    cannot_push: { en: /app: the GitHub token org, own cannot push/, pl: /app: token GitHub org, own nie może wypychać/ },
  };
  const refused = (...missing: MissingItem[]): Partial<TaskRow> => ({ start_refusal: { project: "app", missing } });
  const token = (reason: TokenReason): MissingItem => ({ item: "token", repository: "app", reason, ...(reason === "none" ? {} : { names: ["org", "own"] }) });

  beforeEach(() => {
    width(1280);
    (openProjectSettings as jest.Mock).mockClear();
  });

  it.each(["en", "pl"] as const)("names every missing item in %s, with the project's settings", async (locale) => {
    localeStore.getState().setLocale(locale);
    const { task, push, press } = await mounted();
    const all = Object.keys(reasons) as TokenReason[];
    await push(...all.map((reason, at) => task(reason, "todo", at, refused(token(reason)))));
    for (const reason of all) {
      expect(screen.getByTestId(`task-refusal-${reason}`)).toHaveTextContent(reasons[reason][locale]);
      expect(screen.queryByTestId(`task-refusal-author-docs-${reason}`)).toBeNull();
    }
    await press("task-refusal-settings-none");
    expect(openProjectSettings).toHaveBeenCalledTimes(1);
  });

  it("names a missing author with the guide's page too, beside a missing token", async () => {
    localeStore.getState().setLocale("en");
    const { task, push, press } = await mounted();
    await push(task("a", "todo", 0, refused(token("none"), { item: "author" })));
    const shown = screen.getByTestId("task-refusal-a");
    expect(shown).toHaveTextContent(/no GitHub token/);
    expect(shown).toHaveTextContent(/No Git author/);
    await press("task-refusal-author-docs-a");
    expect(openExternalLink).toHaveBeenCalledWith(DAEMON_AUTHOR_DOCS_URL);
    // The next start that is not refused for it clears it.
    await push(task("a", "plan", 0));
    expect(screen.queryByTestId("task-refusal-a")).toBeNull();
  });
});

describe("a start refused for the project's flow (#3060 FR-013, FR-022, FR-023)", () => {
  // Typed as a complete record: a new reason of the wire does not compile without a line here.
  const reasons: Record<FlowUnread, { en: RegExp; pl: RegExp; settings: boolean }> = {
    not_on_github: { en: /not on github\.com/, pl: /nie jest na github\.com/, settings: true },
    no_answer: { en: /GitHub gave no answer in time/, pl: /GitHub nie odpowiedział na czas/, settings: false },
    refused: { en: /GitHub refused to answer/, pl: /GitHub odmówił odpowiedzi/, settings: true },
    not_found: { en: /does not exist, or the project's token does not see it/, pl: /nie istnieje albo token projektu/, settings: true },
    // GitHub may not have been asked: the issue's repository can have left the project, or have no token.
    labels_unread: { en: /The labels of the task's issue could not be read/, pl: /Nie udało się odczytać etykiet zgłoszenia/, settings: true },
    check_failed: { en: /could not be checked/, pl: /nie udało się ich sprawdzić/, settings: false },
    still_being_read: { en: /the flows of other projects were still being read/, pl: /trwało odczytywanie przepływów innych projektów/, settings: false },
  };
  const refused = (flow_refusal: FlowRefusal): Partial<TaskRow> => ({ flow_refusal });
  const mistakes = (over: object = {}): Partial<TaskRow> =>
    refused({ kind: "mistakes", commit: "1a2b3c4d5e6f", mistakes: [{ file: "flow.toml", line: 4, where: "chek", reason: "unknown action" }, { file: "worker.md", reason: "not closed" }], ...over });

  beforeEach(() => {
    width(1280);
    localeStore.getState().setLocale("en");
    (openProjectSettings as jest.Mock).mockClear();
    (openExternalLink as jest.Mock).mockClear();
  });

  it.each(["en", "pl"] as const)("says in %s what could not be read, with the server's own words", async (locale) => {
    localeStore.getState().setLocale(locale);
    const { task, push, press } = await mounted();
    const all = Object.keys(reasons) as FlowUnread[];
    await push(...all.map((reason, at) => task(reason, "todo", at, refused({ kind: "unreadable", reason, detail: `the detail of ${reason}` }))));
    for (const reason of all) {
      const shown = screen.getByTestId(`task-flow-refusal-${reason}`);
      expect(shown).toHaveTextContent(reasons[reason][locale]);
      expect(shown).toHaveTextContent(new RegExp(`the detail of ${reason}`));
      expect(screen.queryByTestId(`task-flow-settings-${reason}`) !== null).toBe(reasons[reason].settings);
    }
    await press("task-flow-settings-refused");
    expect(openProjectSettings).toHaveBeenCalledTimes(1);
    await press("task-flow-docs-refused");
    expect(openExternalLink).toHaveBeenCalledWith(FLOW_START_DOCS_URL);
  });

  it("names each mistake as the check does, and how many more there are", async () => {
    const { task, push, press } = await mounted();
    await push(task("a", "todo", 0, mistakes()), task("b", "todo", 1, mistakes({ more: 1 })));
    expect(screen.getAllByTestId(/^task-flow-mistake-a-/)).toHaveLength(2);
    expect(screen.getByTestId("task-flow-mistake-a-0")).toHaveTextContent("flow.toml:4: unknown action");
    expect(screen.getByTestId("task-flow-mistake-a-1")).toHaveTextContent("worker.md: not closed");
    expect(screen.getByTestId("task-flow-refusal-a")).toHaveTextContent(/Read at commit 1a2b3c4\./);
    // Not every mistake is one of the files: a variable that no worker has is set for the project's workers.
    expect(screen.getByTestId("task-flow-refusal-a")).toHaveTextContent(/or set what the project's workers lack/);
    expect(screen.getByTestId("task-flow-refusal-a")).not.toHaveTextContent(/more/);
    expect(screen.getByTestId("task-flow-refusal-b")).toHaveTextContent(/and 1 more mistake\./);
    await press("task-flow-docs-a");
    expect(openExternalLink).toHaveBeenCalledWith(FLOW_MISTAKES_DOCS_URL);
  });

  it("names what an issue lacks, beside a refusal for access, and both go with a good start", async () => {
    const { task, push } = await mounted();
    const access: MissingItem = { item: "author" };
    await push(task("a", "todo", 0, { ...refused({ kind: "not_ready", missing: ["No goal", "No scope"] }), start_refusal: { project: "app", missing: [access] } }));
    expect(screen.getByTestId("task-flow-refusal-a")).toHaveTextContent(/the issue is not ready.*No goal.*No scope/);
    expect(screen.getByTestId("task-refusal-a")).toHaveTextContent(/No Git author/);
    await push(task("a", "plan", 0));
    expect(screen.queryByTestId("task-flow-refusal-a")).toBeNull();
    expect(screen.queryByTestId("task-refusal-a")).toBeNull();
  });
});

describe("every phase, cause and wait has words in both languages (#2814 SC-007)", () => {
  beforeEach(() => width(1280));
  // Typed as complete records: a new cause of the wire does not compile without a line here.
  const blocks: Record<BlockCause, true> = {
    question: true,
    dependency: true,
    project_unselected: true,
    project_removed: true,
    bounce_limit: true,
    worker_failed: true,
    worker_stopped: true,
    workspace_lost: true,
    pr_closed: true, unreachable: true, waiting_for_room: true, go_ahead: true,
  };
  const waits: Record<WaitCause["cause"], WaitCause> = {
    phase: { cause: "phase", phase: "ci" },
    checks: { cause: "checks" },
    no_checks: { cause: "no_checks" },
    checks_failed: { cause: "checks_failed" },
    github_unreadable: { cause: "github_unreadable", reason: "rate_limited" },
    dependency: { cause: "dependency" },
    on_hold_dependency: { cause: "on_hold_dependency" },
    machine: { cause: "machine" },
    decision: { cause: "decision" },
    github_review: { cause: "github_review" },
    github_rule: { cause: "github_rule" },
    merge_refused: { cause: "merge_refused" },
    draft: { cause: "draft" },
  };

  it.each([
    ["en", en],
    ["pl", pl],
  ] as const)("%s", (_locale, catalog) => {
    for (const key of [...Object.values(PHASE_KEY), ...Object.values(BLOCK_KEY), ...Object.values(WAIT_KEY), ...Object.values(LACKS_KEY), ...Object.values(OUTSIDE_KEY)]) expect(catalog).toHaveProperty([key]);
  });

  it.each(["en", "pl"] as const)("shows each cause on an item in %s", async (locale) => {
    localeStore.getState().setLocale(locale);
    const { task, push } = await mounted();
    await push(
      ...(Object.keys(blocks) as BlockCause[]).map((cause, at) => task(`b-${cause}`, "todo", at, { blocks: [{ cause }] })),
      ...Object.values(waits).map((waiting, at) => task(`w-${waiting.cause}`, "ci", 10 + at, { waiting })),
    );
    for (const cause of Object.keys(blocks)) expect(screen.getByTestId(`task-block-b-${cause}-${cause}`)).toHaveTextContent(locale === "en" ? /^.*Blocked: \w/ : /Zablokowane: \w/);
    for (const cause of Object.keys(waits)) expect(screen.getByTestId(`task-wait-w-${cause}`)).toHaveTextContent(/\w{3}/);
  });
});

describe("the position of a task that waits for IMPLEMENT (#2903 FR-004, FR-005)", () => {
  beforeEach(() => width(1280));

  it.each([
    ["en", "Paused: waits for a free place in Implement, position 2", "Paused: waits for a free place in Implement", "Waits for the checks"],
    ["pl", "Wstrzymane: czeka na wolne miejsce w fazie Implementacja, pozycja 2", "Wstrzymane: czeka na wolne miejsce w fazie Implementacja", "Czeka na wyniki testów"],
  ] as const)("reads in %s as one text, and only when the position is there", async (locale, placed, plain, checks) => {
    localeStore.getState().setLocale(locale);
    const { task, push } = await mounted();
    await push(
      task("a", "plan", 0, { waiting: { cause: "phase", phase: "implement", position: 2 } }),
      task("b", "plan", 1, { waiting: { cause: "phase", phase: "implement" } }),
      task("c", "ci", 2, { waiting: { cause: "checks" } }),
    );
    // One text node in the one mark, so a screen reader reads the wait and the position together.
    expect(within(screen.getByTestId("task-wait-a")).getByText(placed)).toBeTruthy();
    expect(within(screen.getByTestId("task-wait-b")).getByText(plain)).toBeTruthy();
    expect(within(screen.getByTestId("task-wait-c")).getByText(checks)).toBeTruthy();
  });
});

const held = (over: Partial<NonNullable<TaskRow["hold"]>> = {}): Partial<TaskRow> => ({ holds_slot: false, hold: { since: 1_700_000_000, by: { kind: "user", name: "jaro" }, ...over } });
const marked = (place: number, lacks?: FirstLacks): Partial<TaskRow> => ({ first: { place, since: 1_700_000_000, by: { kind: "user", name: "jaro" }, ...(lacks ? { lacks } : {}) } });

describe("tasks on hold and first tasks (#2956 US4)", () => {
  beforeEach(() => {
    width(1280);
    localeStore.getState().setLocale("en");
  });

  it("counts them beside the paused ones and leaves only the rejection", () => {
    const review = row("a", "review_ship", 0, held());
    const s = snap([review, row("b", "review_ship", 1, { holds_slot: false }), row("c", "todo", 2, held())]);
    const column = (id: string) => boardOf(s, PROJECT, "c1").find((c) => c.id === id)!;
    expect(column("review_ship")).toMatchObject({ count: 0, paused: 1, onHold: 1 });
    expect(column("todo")).toMatchObject({ count: 1, onHold: 1 });
    expect([mayDecide(review), mayDecide(review, true)]).toEqual([false, true]);
    const refused = { ...review, waiting: { cause: "merge_refused" as const }, decision: { kind: "approve" as const, at: 1, merging: false } };
    expect([mayRetry(refused), mayRetry({ ...refused, hold: null })]).toEqual([false, true]);
  });

  it("says what is still short of each kind of room", () => {
    const taker = (task: string, frees: number[]) => ({ task, title: task, project: PROJECT, coordinator: "c1", phase: "plan" as const, frees, pickable: true });
    const plan = { room: { kind: "phase" as const, project: PROJECT, phase: "plan" as const }, count: 3, limit: 2, short: 2 };
    const all = { room: { kind: "all_projects" as const }, count: 8, limit: 8, short: 1 };
    const room = { full: [plan, all], takers: [taker("a", [0, 1]), taker("b", [0])] };
    const short = (...picks: string[]) => stillShort(room, new Set(picks)).map((f) => [f.room.kind, f.short]);
    expect(short()).toEqual([["phase", 2], ["all_projects", 1]]);
    expect(short("b")).toEqual([["phase", 1], ["all_projects", 1]]);
    expect(short("a", "b")).toEqual([]);
  });

  it("shows who put a task on hold and why it waits, and resumes it", async () => {
    const { mock, task, push, press } = await mounted();
    await push(
      task("a", "implement", 0, held({ stopping: true, for_task: "b" })),
      task("b", "implement", 1),
      task("c", "ci", 2, { holds_slot: false, waits_since: 1_700_000_000 }),
      task("d", "plan", 3, { ...held({ by: { kind: "coordinator" } }), pod: { state: "running" } }),
    );
    expect(screen.getByTestId(`${BOARD}-implement-on-hold`)).toHaveTextContent("1 on hold");
    expect(screen.queryByTestId(`${BOARD}-implement-paused`)).toBeNull();
    expect(screen.getByTestId("task-hold-mark-a")).toHaveTextContent(/On hold · jaro · so that Task b runs first$/);
    expect(screen.getByTestId("task-hold-stopping-a")).toBeTruthy();
    expect(screen.getByTestId("task-hold-mark-d")).toHaveTextContent(/the coordinator$/);
    expect(screen.getByTestId("task-d")).not.toHaveTextContent(/keeps its place/);
    expect(screen.getByTestId("task-resumed-c")).toHaveTextContent(/Waits for a free place$/);
    // Its worker did not come back: it waits for the user, not for a place (#2968 FR-009).
    await push(task("c", "implement", 2, { holds_slot: false, waits_since: 1_700_000_000, blocks: [{ cause: "worker_failed" }] }));
    expect(screen.queryByTestId("task-resumed-c")).toBeNull();
    // The column is not empty, though nothing counts in it.
    expect(inColumn("plan").queryByText("No items")).toBeNull();
    const resume = jest.spyOn(mock.api.orchestrator, "resumeTask");
    await press("task-resume-a");
    expect(resume).toHaveBeenCalledWith("a");
    expect(screen.queryByTestId("task-hold-mark-a")).toBeNull();
    await press("task-hold-b");
    expect(screen.getByTestId("task-hold-mark-b")).toBeTruthy();
  });

  it("keeps showing what the checks of a held task say, and no wait for room", async () => {
    const { task, push } = await mounted();
    const waits: NonNullable<TaskRow["waiting"]>[] = [{ cause: "checks" }, { cause: "no_checks" }, { cause: "checks_failed" }, { cause: "github_unreadable", reason: "no_token" }];
    await push(
      ...waits.map((waiting, i) => task(waiting.cause, "ci", i, { ...held(), waiting })),
      task("room", "implement", 9, { ...held(), waiting: { cause: "phase", phase: "implement" } }),
    );
    expect(screen.getByTestId("task-wait-checks_failed")).toHaveTextContent(/The checks failed$/);
    for (const { cause } of waits) expect(screen.getByTestId(`task-wait-${cause}`)).toBeTruthy();
    expect(screen.queryByTestId("task-wait-room")).toBeNull();
  });

  it("names what a first task lacks, and marks the holders that need a person", async () => {
    const { id, task, push } = await mounted();
    const full = [
      { room: { kind: "phase" as const, project: PROJECT, phase: "implement" as const }, count: 2, limit: 2, short: 1 },
      { room: { kind: "machine" as const }, count: 5, short: 1, outside: ["user_sessions" as const] },
    ];
    const takers = [{ task: "b", title: "Task b", project: PROJECT, coordinator: id, phase: "implement" as const, needs_person: true, frees: [0], pickable: true }];
    await push(
      task("a", "todo", 0, marked(1, { cause: "room", full, takers })),
      task("b", "implement", 1),
      task("c", "todo", 2, marked(2, { cause: "coordinator_stopped" })),
      task("d", "todo", 3, { ...marked(3, { cause: "dependency", on_hold: true }), after: "b" }),
      task("e", "todo", 4, marked(4, { cause: "no_space", next_try: 1_700_000_000 })),
    );
    expect(screen.getByTestId("task-first-mark-a")).toHaveTextContent(/First$/);
    expect(screen.getByTestId("task-first-mark-c")).toHaveTextContent(/number 2 in order$/);
    expect(screen.getByTestId("task-first-lacks-a")).toHaveTextContent(/Implement of .*\(2 of 2\); its machine, also taken by sessions of users$/);
    expect(screen.getByTestId("task-first-holder-a-b")).toHaveTextContent(/^Task b: Implement .* waits for a person$/);
    expect(screen.getByTestId("task-first-lacks-c")).toHaveTextContent(/coordinator does not run$/);
    expect(screen.getByTestId("task-first-lacks-d")).toHaveTextContent(/on hold: Task b$/);
    expect(screen.getByTestId("task-first-lacks-e")).toHaveTextContent(/Next try: .*2023/);
  });

  it("offers them on another coordinator's items too, and to no viewer or ended task", async () => {
    const { mock, second, task, push } = await mounted();
    await push(task("a", "implement", 0, { coordinator: second }), task("z", "done", 1));
    await openTaskMenu("a");
    await openTaskMenu("z");
    for (const name of ["hold", "first"]) {
      expect(screen.getByTestId(`task-${name}-a`)).toBeTruthy();
      expect(screen.queryByTestId(`task-${name}-z`)).toBeNull();
    }
    await act(async () => mock.control.setRole("viewer"));
    await openTaskMenu("a");
    for (const name of ["hold", "first"]) expect(screen.queryByTestId(`task-${name}-a`)).toBeNull();
  });

  describe("the dialog", () => {
    const open = async () => {
      const page = await mounted();
      await page.push(
        page.task("a", "plan", 0),
        page.task("b", "plan", 1),
        page.task("c", "plan", 2, { blocks: [{ cause: "question" }] }),
        page.task("first", "todo", 3, { after: "a", waiting: { cause: "dependency" } }),
      );
      return page;
    };

    it("asks which tasks go on hold, says when it is enough, and runs the task first", async () => {
      const { mock, press } = await open();
      await press("task-first-first");
      expect(screen.getByTestId("run-first-before-a")).toHaveTextContent(/comes before this task and cannot be put on hold$/);
      expect(screen.getByTestId("run-first-pick-c")).toHaveTextContent(/waits for a person$/);
      expect(screen.getByTestId("run-first-after")).toHaveTextContent(/Task a$/);
      expect(screen.getByTestId("run-first-enough")).toHaveTextContent(/Not enough yet.*1 more place of Plan/);
      await press("run-first-pick-b");
      expect(screen.getByTestId("run-first-enough")).toHaveTextContent(/Enough: 1 task goes on hold.$/);
      const run = jest.spyOn(mock.api.orchestrator, "runTaskFirst");
      await press("run-first-submit");
      expect(run).toHaveBeenCalledWith("first", ["b"]);
      expect(screen.queryByTestId("run-first-dialog")).toBeNull();
      expect(screen.getByTestId("task-hold-mark-b")).toBeTruthy();
      expect(screen.getByTestId("task-first-mark-first")).toBeTruthy();
    });

    it("says that there is room, and marks the task without a pick", async () => {
      const { mock, task, push, press } = await mounted();
      await push(task("first", "todo", 0));
      await press("task-first-first");
      expect(screen.getByTestId("run-first-enough")).toHaveTextContent(/nothing has to be put on hold/);
      const run = jest.spyOn(mock.api.orchestrator, "runTaskFirst");
      await press("run-first-submit");
      expect(run).toHaveBeenCalledWith("first", []);
      await press("task-unfirst-first");
      expect(screen.queryByTestId("task-first-mark-first")).toBeNull();
    });

    it("shows a failed read with a retry, a refused order in words, and a task that ended", async () => {
      const { mock, task, push, press } = await open();
      const read = jest.spyOn(mock.api.orchestrator, "getFirstRoom").mockRejectedValue(new ApiError("internal"));
      await press("task-first-first");
      expect(screen.getByTestId("run-first-unread")).toBeTruthy();
      expect(screen.getByTestId("run-first-submit")).toBeDisabled();
      // It does not scroll away with the list.
      expect(within(screen.getByTestId("run-first-body")).queryByTestId("run-first-unread")).toBeNull();
      read.mockRestore();
      await press("run-first-again");
      expect(screen.queryByTestId("run-first-unread")).toBeNull();
      jest.spyOn(mock.api.orchestrator, "runTaskFirst").mockRejectedValue(new ApiError("refused", "held_dependency"));
      await press("run-first-submit");
      expect(screen.getByTestId("run-first-failure")).toHaveTextContent(/Choose without that one/);
      // Somebody else held one meanwhile: the list follows.
      await push(task("b", "plan", 1, held()));
      expect(screen.queryByTestId("run-first-pick-b")).toBeNull();
      await push(task("first", "cancelled", 3));
      expect(screen.getByTestId("run-first-gone")).toBeTruthy();
      expect(screen.getByTestId("run-first-submit")).toBeDisabled();
    });

    it("stays not enough when every place for pods is held by workers that run (all_pods_taken)", async () => {
      const { mock, press } = await open();
      const taker = (task: string) => ({ task, title: `Task ${task}`, project: PROJECT, coordinator: "c1", phase: "plan" as const, frees: [], pickable: true });
      const room: FirstRoom = { task: "first", full: [{ room: { kind: "pods" }, count: 2, limit: 2, short: 1 }], takers: [taker("b"), taker("c")] };
      jest.spyOn(mock.api.orchestrator, "getFirstRoom").mockResolvedValue(room);
      await press("task-first-first");
      for (const id of ["b", "c"]) {
        await press(`run-first-pick-${id}`);
        expect(screen.getByTestId(`run-first-pick-${id}`)).toBeChecked();
      }
      expect(screen.getByTestId("run-first-enough")).toHaveTextContent(/Not enough yet.*1 more/);
    });

    it("says who has the room when no task does", async () => {
      const { mock, task, push, press } = await mounted();
      await push(task("first", "todo", 0));
      const room: FirstRoom = { task: "first", full: [{ room: { kind: "pods" }, count: 2, limit: 2, short: 1, outside: ["kept_pods"] }], takers: [] };
      jest.spyOn(mock.api.orchestrator, "getFirstRoom").mockResolvedValue(room);
      await press("task-first-first");
      expect(screen.getByTestId("run-first-none")).toBeTruthy();
      expect(screen.getByTestId("run-first-dialog")).toHaveTextContent(/taken by kept pods/);
    });
  });
});

describe("a dead worker (#2904)", () => {
  beforeEach(() => {
    width(1280);
    localeStore.getState().setLocale("en");
  });

  const dead = (cause: BlockCause = "worker_stopped"): Partial<TaskRow> => ({ unit: "u1", holds_slot: false, slot_released: true, blocks: [{ cause }] });

  it("says that a released item holds no place, and counts it in the column", async () => {
    const { task, push } = await mounted();
    await push(task("a", "implement", 0, dead()), task("b", "ci", 1, { ...dead(), slot_released: undefined, holds_slot: true }), task("c", "ci", 2, { holds_slot: false }));
    expect(screen.getByTestId("task-released-a")).toHaveTextContent(/Holds no place$/);
    const marks = inColumn("implement").getAllByTestId(/^task-(block|released)-a/);
    expect(marks.map((m) => m.props.testID)).toEqual(["task-block-a-worker_stopped", "task-released-a"]);
    expect(screen.getByTestId(`${BOARD}-implement-count`)).toHaveTextContent("0/2");
    expect(screen.getByTestId(`${BOARD}-implement-released`)).toHaveTextContent("1 without a place");
    expect(screen.queryByTestId(`${BOARD}-implement-paused`)).toBeNull();
    // The column is not empty, though nothing counts in it.
    expect(inColumn("implement").queryByText("No items")).toBeNull();
    expect(screen.queryByTestId("task-released-b")).toBeNull();
    expect(screen.queryByTestId(`${BOARD}-ci-released`)).toBeNull();
    expect(screen.getByTestId(`${BOARD}-ci-paused`)).toHaveTextContent("1 paused");
  });

  it("says that a released item whose worker runs again waits for a free place", async () => {
    const { task, push } = await mounted();
    await push(task("a", "implement", 0, dead()));
    await push(task("a", "implement", 0, { unit: "u1", holds_slot: false, waits_since: 1_700_000_000, waiting: { cause: "phase", phase: "implement" } }));
    expect(screen.queryByTestId("task-released-a")).toBeNull();
    expect(screen.queryByTestId("task-block-a-worker_stopped")).toBeNull();
    expect(screen.getByTestId("task-resumed-a")).toHaveTextContent(/Waits for a free place$/);
    expect(screen.getByTestId("task-wait-a")).toHaveTextContent(/Paused: waits for a free place in Implement$/);
  });

  it("offers the restart for a stopped or failed worker only, on another coordinator's item too", async () => {
    const { mock, id, second, task, push } = await mounted();
    await act(async () => {
      mock.control.pushBatch([{ kind: "upsert", entity: { type: "child", value: { unit: "u1", coordinator: id, project: PROJECT, session: "s1", state: "stopped", last_activity: 1, prs: [], ready_to_close: false, workspace: [] } } }]);
    });
    const offered = async (over: Partial<TaskRow>, phase: TaskPhase = "implement") => {
      await push(task("a", phase, 0, over));
      if (!screen.queryByTestId("task-first-a") && !screen.queryByTestId("task-open-a")) await openTaskMenu("a");
      return screen.queryByTestId("task-restart-a") !== null;
    };
    expect(await offered(dead())).toBe(true);
    const entries = screen.getAllByTestId(/^task-(open|restart|hold)-a$/).map((e) => e.props.testID);
    expect([...new Set(entries)]).toEqual(["task-open-a", "task-restart-a", "task-hold-a"]);
    expect(await offered(dead("worker_failed"))).toBe(true);
    expect(await offered({ ...dead(), coordinator: second })).toBe(true);
    expect(await offered(dead("unreachable"))).toBe(false);
    expect(await offered(dead("workspace_lost"))).toBe(false);
    expect(await offered({ ...dead(), unit: undefined })).toBe(false);
    expect(await offered({ ...dead(), ...held() })).toBe(false);
    expect(await offered(dead(), "failed")).toBe(false);
    expect(await offered(dead())).toBe(true);
    await act(async () => mock.control.setRole("viewer"));
    expect(await offered(dead())).toBe(false);
  });

  /** `startWorkerSession` that the test answers. */
  const answered = (mock: ReturnType<typeof createMockApi>) => {
    const answers: { resolve(): void; reject(e: unknown): void }[] = [];
    const start = jest.spyOn(mock.api.orchestrator, "startWorkerSession").mockImplementation(() => new Promise<void>((resolve, reject) => void answers.push({ resolve, reject })));
    return { start, answers };
  };

  it("restarts with one press, and says so until the answer, also in another column", async () => {
    const { mock, task, push, press } = await mounted();
    const { start, answers } = answered(mock);
    await push(task("a", "implement", 0, dead()), task("b", "implement", 1, { ...dead(), unit: "u2" }));
    await press("task-restart-a");
    expect(start.mock.calls).toEqual([["u1"]]);
    expect(screen.getByTestId("task-restarting-a")).toHaveAccessibleName("Restarting the worker…");
    expect(screen.queryByTestId("task-restarting-b")).toBeNull();
    await push(task("a", "ci", 0, dead()));
    expect(inColumn("ci").getByTestId("task-restarting-a")).toBeTruthy();
    await openTaskMenu("a");
    expect(screen.getByTestId("task-restart-a")).toBeDisabled();
    await press("task-restart-b");
    expect(start.mock.calls).toEqual([["u1"], ["u2"]]);
    await act(async () => answers[0]!.resolve());
    expect(screen.queryByTestId("task-restarting-a")).toBeNull();
    expect(screen.getByTestId("task-restarting-b")).toBeTruthy();
  });

  it("shows a refusal until the next try, or until the mark is gone", async () => {
    const { mock, task, push, press } = await mounted();
    const { answers } = answered(mock);
    const refuse = (at: number) => act(async () => answers[at]!.reject(new ApiError("refused", "waits_for_room")));
    await push(task("a", "implement", 0, dead()));
    await press("task-restart-a");
    await refuse(0);
    const alert = screen.getByTestId("task-restart-failure-a");
    expect(alert).toHaveTextContent(en["refusal.hold.waitsForRoom"]);
    expect(alert.props.accessibilityRole ?? alert.props.role).toBe("alert");
    await press("task-restart-a");
    expect(screen.queryByTestId("task-restart-failure-a")).toBeNull();
    await refuse(1);
    expect(screen.getByTestId("task-restart-failure-a")).toBeTruthy();
    await push(task("a", "implement", 0, { unit: "u1" }));
    expect(screen.queryByTestId("task-restart-failure-a")).toBeNull();
    // The worker dies again: the old refusal is not about that.
    await push(task("a", "implement", 0, dead()));
    expect(screen.queryByTestId("task-restart-failure-a")).toBeNull();
  });

  it("forgets a restart when the caller may change nothing any more", async () => {
    const { mock, task, push, press } = await mounted();
    const { answers } = answered(mock);
    await push(task("a", "implement", 0, dead()));
    await press("task-restart-a");
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("task-restarting-a")).toBeNull();
    await act(async () => answers[0]!.reject(new ApiError("refused", "on_hold")));
    await act(async () => mock.control.setRole("owner"));
    expect(screen.queryByTestId("task-restart-failure-a")).toBeNull();
  });
});

describe("the approval in force for a task (#3247 FR-016)", () => {
  beforeEach(() => {
    width(1280);
    localeStore.getState().setLocale("en");
  });
  const inForce = (value: "required" | "not_required"): Partial<TaskRow> => ({ settings: { approval: { in_force: value, source: { level: "coordinator" }, default: { in_force: value, source: { level: "coordinator" } } } } });
  const approved: Partial<TaskRow> = { decision: { kind: "approve", at: 1, merging: false } };

  it("offers Approve and Withdraw by the task's value, not the project's", async () => {
    const { mock, task, push } = await mounted();
    await push(task("a", "review_ship", 0, inForce("not_required")), task("b", "review_ship", 1, { ...approved, ...inForce("not_required") }));
    await openTaskMenu("a");
    expect(screen.queryByTestId("task-approve-a")).toBeNull();
    expect(screen.getByTestId("task-reject-a")).toBeTruthy();
    await openTaskMenu("b");
    expect(screen.queryByTestId("task-withdraw-b")).toBeNull();
    // The project merges alone; these two wait for the owner all the same.
    await act(async () => void (await mock.api.orchestrator.updateProject(PROJECT, { requireApproval: false })));
    await push(task("c", "review_ship", 2, inForce("required")), task("d", "review_ship", 3, { ...approved, ...inForce("required") }));
    await openTaskMenu("c");
    expect(screen.getByTestId("task-approve-c")).toBeTruthy();
    await openTaskMenu("d");
    expect(screen.getByTestId("task-withdraw-d")).toBeTruthy();
  });

  it("names a project that merges without approval for this coordinator, with the source, and a task that differs", async () => {
    const { mock, id, task, push } = await mounted();
    expect(screen.queryByTestId(`${BOARD}-unapproved`)).toBeNull();
    const change = { setting: "approval" as const, value: "not_required" as const };
    const { projects, tasks } = await mock.api.orchestrator.previewApproval({ kind: "coordinator", coordinator: id, value: change.value });
    await act(async () => void (await mock.api.orchestrator.setCoordinatorSetting(id, change, { projects, tasks })));
    expect(screen.getByTestId(`${BOARD}-unapproved`)).toHaveTextContent(/Merges without approval$/);
    expect(screen.getByTestId(`${BOARD}-unapproved-source`)).toHaveTextContent(en["board.source.coordinator"]);
    await push(task("a", "ci", 0, inForce("not_required")), task("b", "ci", 1, inForce("required")));
    expect(screen.queryByTestId("task-approval-a")).toBeNull();
    expect(screen.getByTestId("task-approval-b")).toHaveTextContent(/Needs approval\. Inherited from the coordinator\.$/);
  });
});

describe("the steps of a task (#3061)", () => {
  beforeEach(() => {
    width(1280);
    localeStore.getState().setLocale("en");
  });

  const NEW = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
  const OLD = "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c";
  const of = (commit: string, repository = "app") => ({ repository, commit });
  const step = (id: string, name: string, state: StepState, more: Partial<StepView> = {}): StepView => ({ id, name, kind: "command", part: "default", state, at: null, attempts: 0, code: null, value: null, reason: null, cut: false, commits: [], clean: true, ...more });
  const action = (name: string, column: string, steps: StepView[], state: ActionView["state"] = { kind: "runs" }): ActionView => ({ action: name, column, state, steps });
  const HEAD = { known: true, version: "1.1", standing: null, passed: 2, total: 11 };
  const ACTIONS: ActionView[] = [
    action("write-plan", "plan", [step("write-plan/1", "write-plan", { kind: "left_out", why: "fast_path" })], { kind: "left_out", why: "fast_path" }),
    action("check", "implement", [
      step("check/1", "test", { kind: "passed" }, { at: 1_700_000_000_000, attempts: 2, commits: [of(NEW)] }),
      step("check/2", "types", { kind: "did_not_apply" }, { code: "replaced", value: "check/1" }),
      step("check/3", "lint", { kind: "failed" }, { code: "exit", value: "3", commits: [of(OLD, "docs")], clean: false }),
      step("check/4", "killed", { kind: "failed" }, { code: "could_not_run", value: "-9" }),
      step("check/5", "slow", { kind: "stopped" }, { reason: "why why", cut: true }),
      step("check/6", "paths", { kind: "did_not_apply" }, { code: "paths", value: "docs/**", cut: true }),
      step("check/7", "lonely", { kind: "left_out", why: "passed_by" }),
    ]),
    action("announce", "implement", [], { kind: "skipped", reason: "Reviews happen on GitHub." }),
    action("choose-flow", "somewhere", [], { kind: "nothing_to_do" }),
  ];

  it("names the flow of a preset with named flows, on the card and with its review rounds (#3062)", async () => {
    const { mock, task, push, press } = await mounted();
    const line = () => screen.getByTestId("task-steps-line-a");
    const show = (steps: TaskRow["steps"]) => push(task("a", "implement", 0, { unit: "u-a", steps }));
    const head = { ...HEAD, flow: "bug", flows: true };
    const standing = { action: "build", step: "build/1", name: "build", stopped: false };
    await show(head);
    expect(line()).toHaveTextContent(/bug/);
    await show({ ...head, standing });
    expect(line()).toHaveTextContent(/bug/);
    await show({ ...head, standing: { ...standing, stopped: true } });
    expect(line()).toHaveTextContent(/bug/);
    mock.control.setTaskSteps("a", { version: "1.1", steps: { standing: null, actions: ACTIONS, flow: "bug", flows: true, rounds: { review: { clean: 1, changes: 2 } } } });
    await press("task-steps-a");
    await act(async () => {});
    expect(await screen.findByText(/bug.*3/)).toBeTruthy();
  });

  it("says in the dialog that no flow is chosen yet (#3062)", async () => {
    const { mock, task, push, press } = await mounted();
    mock.control.setTaskSteps("a", { version: "1.1", steps: { standing: null, actions: ACTIONS, flows: true } });
    await push(task("a", "implement", 0, { unit: "u-a", steps: HEAD }));
    await press("task-steps-a");
    await act(async () => {});
    expect(screen.getByText(/No flow is chosen yet\. Its steps follow\./)).toBeTruthy();
  });

  it("says on the card where the flow stands", async () => {
    const { task, push } = await mounted();
    const line = () => screen.getByTestId("task-steps-line-a");
    const show = (steps: TaskRow["steps"]) => push(task("a", "implement", 0, { steps }));
    const standing = { action: "build", step: "build/1", name: "build", stopped: false };
    await show({ ...HEAD, standing });
    expect(line()).toHaveTextContent(/Step: build, build — under way/);
    await show(HEAD);
    expect(line()).toHaveTextContent(/Steps: 2 of 11 passed/);
    await show({ ...HEAD, standing: { ...standing, stopped: true, code: "changes" } });
    expect(line()).toHaveTextContent(/Stopped at build, build: the coordinator is asked/);
    expect(line()).toHaveTextContent(/The reviewer asks for changes/);
    await show({ ...HEAD, standing: { ...standing, stopped: true } });
    expect(line()).toHaveTextContent(/the coordinator is asked$/);
    await show({ known: false });
    expect(line()).toHaveTextContent(/Steps not known/);
  });

  it("names each missing step of a refused report on the card", async () => {
    const { task, push } = await mounted();
    const missing = (id: string, known: NonNullable<TaskRow["refused_reports"]>[number]["missing"][number]["known"]) => ({ action: "review", id, name: id, known });
    const report = {
      repository: "shop",
      number: 5,
      commit: NEW,
      missing: [
        missing("r1", { kind: "never_ran" }),
        missing("r2", { kind: "under_way" }),
        missing("r3", { kind: "other_commit", result: "passed", commit: OLD }),
        missing("r4", { kind: "other_commit", result: "passed", commit: null }),
        missing("r5", { kind: "other_commit", result: "did_not_apply", commit: null }),
        missing("r6", { kind: "other_commit", result: "did_not_apply", commit: OLD }),
        missing("r7", { kind: "uncommitted", result: "passed" }),
        missing("r8", { kind: "uncommitted", result: "did_not_apply" }),
        missing("r9", { kind: "failed", reason: "tests are red", cut: false, commit: null }),
        missing("r10", { kind: "stopped", reason: null, cut: false, commit: null }),
      ],
    };
    await push(task("a", "implement", 0, { refused_reports: [report] }));
    const shown = screen.getByTestId("task-refused-a-shop#5");
    for (const text of [/Not accepted: shop#5/, /for commit 1a2b3c4/, /r1: never ran/, /r2: is under way/, /r3: passed for another commit, 9f8e7d6/, /r7: passed with uncommitted files/, /r8: did not apply with uncommitted files/, /r9: failed: tests are red/, /r10: stopped/, /The worker runs these steps and reports again\./])
      expect(shown).toHaveTextContent(text);
    await push(task("a", "ci", 0, { refused_reports: [report] }));
    expect(screen.getByTestId("task-refused-a-shop#5")).toHaveTextContent(/The task goes on with its accepted pull requests\./);
  });

  it("opens the dialog with every step, its commit and its reason", async () => {
    const { mock, task, push, press } = await mounted();
    mock.control.setTaskSteps("a", { version: "1.1", steps: { standing: null, actions: ACTIONS } });
    await push(task("a", "implement", 0, { unit: "u-a", steps: HEAD }));
    await act(async () => {
      mock.control.pushBatch([
        { kind: "upsert", entity: { type: "pr", value: { key: `${PROJECT}/app#7`, coordinator: "c1", project: PROJECT, repository: "app", number: 7, state: "open", ci: "passing", review: "none", units: ["u-a"], head: OLD.slice(0, 7), head_full: OLD } } },
      ]);
    });
    await press("task-steps-a");
    await act(async () => {});
    const stepRow = (id: string) => screen.getByTestId(`task-step-${id}`);
    expect(stepRow("check/1")).toHaveTextContent(/passed.*for an older commit.*app commit 1a2b3c4.*2 of 3 attempts used/);
    expect(stepRow("check/2")).toHaveTextContent(/The step test took its place/);
    expect(stepRow("check/3")).toHaveTextContent(/with uncommitted files.*docs commit 9f8e7d6.*Its command ended with code 3/);
    expect(stepRow("check/4")).toHaveTextContent(/signal 9 ended it/);
    expect(stepRow("check/5")).toHaveTextContent(/why why… \(shortened\)/);
    expect(stepRow("check/6")).toHaveTextContent(/\(shortened\)/);
    expect(stepRow("check/7")).toHaveTextContent(/left out/);
    expect(screen.getByTestId("task-action-write-plan")).toHaveTextContent(/The task is on the fast path/);
    expect(screen.getByTestId("task-action-announce")).toHaveTextContent(/Skipped in the project's flow files: Reviews happen on GitHub\./);
    expect(screen.getByTestId("task-action-choose-flow")).toHaveTextContent(/This action has no steps/);
    await act(async () => void fireEvent.press(screen.getByText("Close")));
    expect(screen.queryByTestId("task-steps-list")).toBeNull();
  });

  it("says that the steps are loading, unread or unknown, and reads them again", async () => {
    const { mock, task, push, press } = await mounted();
    await push(task("a", "implement", 0, { steps: HEAD }));
    let refuse: (e: unknown) => void = () => {};
    mock.control.setTaskSteps("a", new Promise((_, no) => (refuse = no)));
    await press("task-steps-a");
    expect(screen.getByTestId("task-steps-loading")).toBeTruthy();
    await act(async () => refuse(new ApiError("refused", "not_found")));
    expect(screen.getByTestId("task-steps-failed")).toHaveTextContent(/The steps could not be read/);
    mock.control.setTaskSteps("a", { version: "1.1", steps: { standing: null, actions: ACTIONS } });
    await act(async () => void fireEvent.press(screen.getByText("Try again")));
    expect(screen.queryByTestId("task-steps-failed")).toBeNull();
    expect(screen.getByTestId("task-step-check/1")).toBeTruthy();
    await push(task("a", "implement", 0, { steps: { known: false } }));
    expect(screen.getByTestId("task-steps-unknown")).toHaveTextContent(/Steps not known/);
  });
});
