// #2814 US2 (T009): the board of a coordinator's page from the mock's feed: columns with `n/limit`,
// paused items as a second number, marks and causes in words, the items of another coordinator, the
// moves of TODO, the plan, a phone's phase selector; a viewer reads.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { StyleSheet } from "react-native";
import { ApiError } from "@micold/protocol";
import type { BlockCause, MissingItem, Snapshot, TaskPhase, TaskRow, TokenReason, WaitCause } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { BLOCK_KEY, boardOf, boardProjects, movesOf, PHASE_KEY, reachedCap, WAIT_KEY } from "../../../src/features/coordination/board";
import { CoordinatorPage } from "../../../src/features/coordination/CoordinatorPage";
import { coordinatorTabKey } from "../../../src/features/coordination/useCoordinatorTab";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import en from "../../../src/i18n/en.json";
import pl from "../../../src/i18n/pl.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { DAEMON_AUTHOR_DOCS_URL } from "../../../src/platform/docs";
import { openProjectSettings } from "../../../src/features/workspaces/openProjectSettings";
import { openExternalLink } from "../../../src/platform/openLink";
import { renderWithApi } from "../../support/renderWithApi";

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
    expect(boardOf({ ...s, projectBoards: [] }, PROJECT, "c1")[1]).toEqual({ id: "plan", items: [expect.anything()], count: 1, paused: 0 });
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
  const { view } = renderWithApi(
    <SnapshotProvider>
      <CoordinatorPage id={id} onBack={() => {}} />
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
  const press = async (testID: string) => {
    await act(async () => {
      fireEvent.press(screen.getByTestId(testID));
    });
  };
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
    expect(screen.getByTestId(`${BOARD}-empty`)).toHaveTextContent("The coordinator has queued nothing in this project.");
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
    expect(screen.getByTestId("task-cancel-a")).toBeTruthy();
    expect(screen.queryByTestId("task-cancel-b")).toBeNull();
  });

  it("moves and cancels in TODO only; nothing starts", async () => {
    const { mock, id, task, push, press } = await mounted();
    await push(task("a", "todo", 0), task("b", "todo", 1), task("c", "todo", 2), task("r", "plan", 3));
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

  it("offers a viewer the board and no action", async () => {
    const { mock, task, push } = await mounted();
    await act(async () => mock.control.setRole("viewer"));
    await push(task("a", "todo", 0));
    expect(screen.getByTestId("task-a")).toBeTruthy();
    for (const action of ["up", "down", "cancel"]) expect(screen.queryByTestId(`task-${action}-a`)).toBeNull();
    await push(task("b", "implement", 1, { after: "a", blocks: [{ cause: "dependency" }] }));
    expect(screen.getByTestId("task-block-b-dependency")).toBeTruthy();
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
    for (const other of ["c", "d", "e"]) expect(screen.queryByTestId(`task-dependency-${other}`)).toBeNull();
    expect(screen.getByLabelText("Remove the dependency of Task b")).toBeTruthy();
    await press("task-dependency-b");
    expect(screen.queryByTestId("task-block-b-dependency")).toBeNull();
    expect(screen.queryByTestId("task-dependency-b")).toBeNull();
    const b = (await mock.api.orchestrator.listQueue(id)).find((t) => t.id === "b")!;
    expect(b).not.toHaveProperty("after");
    expect(b.phase).toBe("ci");
    expect(screen.getByTestId("task-dependency-a")).toBeTruthy();
  });

  it("says in words that a dependency is no longer in the way", async () => {
    const { mock, task, push, press } = await mounted();
    await push(task("a", "ci", 0, { after: "x", blocks: [{ cause: "dependency" }] }));
    jest.spyOn(mock.api.orchestrator, "removeTaskDependency").mockRejectedValue(new ApiError("refused", "not_blocked"));
    await press("task-dependency-a");
    expect(screen.getByTestId("task-failure-a")).toHaveTextContent("The task it comes after no longer blocks this one.");
  });

  it("shows one column at a time on a phone, behind a selector with the counts", async () => {
    width(400);
    const { task, push, press } = await mounted();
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
    pr_closed: true,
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
    for (const key of [...Object.values(PHASE_KEY), ...Object.values(BLOCK_KEY), ...Object.values(WAIT_KEY)]) expect(catalog).toHaveProperty([key]);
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
