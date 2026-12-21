// #2778 M5 (T065): the coordinator page's queue from the mock's feed: rows in position order with
// state, blocked cause and the task each waits for; the user moves and cancels; a viewer reads.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import type { TaskRow } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { CoordinatorPage } from "../../src/features/coordinators/CoordinatorPage";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

const PROJECT = "remote:github.com/acme-org/app";

async function mounted() {
  const mock = createMockApi();
  const { id } = await mock.api.orchestrator.createCoordinator("payments", [PROJECT]);
  const { view } = renderWithApi(
    <SnapshotProvider>
      <CoordinatorPage id={id} onBack={() => {}} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  const task = (tid: string, position: number, over: Partial<TaskRow> = {}): TaskRow => ({
    id: tid,
    coordinator: id,
    title: `Task ${tid}`,
    project: PROJECT,
    state: "queued",
    position,
    ...over,
  });
  const push = async (...tasks: TaskRow[]) => {
    await act(async () => {
      mock.control.pushBatch(tasks.map((value) => ({ kind: "upsert" as const, entity: { type: "task" as const, value } })));
    });
  };
  return { mock, id, task, push };
}

const rowText = (tid: string) => screen.getByTestId(`task-row-${tid}`).props.children as string;

describe("the queue pane (#2778 M5)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the empty state, then rows in position order with state, cause and after", async () => {
    const { task, push } = await mounted();
    expect(screen.getByTestId("queue-empty")).toBeTruthy();
    await push(
      task("t2", 1, { after: "t1", state: "blocked", cause: "dependency" }),
      task("t1", 0, { state: "failed" }),
      task("t3", 2, { state: "running", unit: "u1" }),
    );
    expect(rowText("t1")).toBe("1. Task t1 (Failed)");
    expect(rowText("t2")).toBe("2. Task t2 (Blocked)");
    expect(rowText("t3")).toBe("3. Task t3 (Running)");
    expect(screen.getByTestId("task-cause-t2")).toHaveTextContent("Blocked: the task it waits for did not succeed");
    expect(screen.getByTestId("task-after-t2")).toHaveTextContent("Waits for: Task t1");
    // Only a queued or blocked task can be moved or cancelled.
    expect(screen.queryByTestId("task-cancel-t3")).toBeNull();
    expect(screen.queryByTestId("task-cancel-t1")).toBeNull();
    expect(screen.getByTestId("task-cancel-t2")).toBeTruthy();
  });

  it("moves among the unfinished tasks, as the orchestrator counts positions", async () => {
    const { mock, id, task, push } = await mounted();
    // A finished task first, then two queued ones sharing a position: the feed's order breaks the tie.
    await push(task("f", 0, { state: "done" }), task("z", 1), task("a", 1));
    expect(rowText("z")).toBe("2. Task z (Queued)");
    expect(rowText("a")).toBe("3. Task a (Queued)");
    expect(screen.getByTestId("task-up-z")).toBeDisabled();
    await act(async () => {
      fireEvent.press(screen.getByTestId("task-up-a"));
    });
    const queued = (await mock.api.orchestrator.listQueue(id)).filter((t) => t.state === "queued").sort((x, y) => x.position - y.position);
    expect(queued.map((t) => t.id)).toEqual(["a", "z"]);
  });

  it("moves a task down and cancels another; nothing starts", async () => {
    const { mock, id, task, push } = await mounted();
    await push(task("a", 0), task("b", 1), task("c", 2));
    await act(async () => {
      fireEvent.press(screen.getByTestId("task-down-a"));
    });
    const queue = async () => (await mock.api.orchestrator.listQueue(id)).sort((x, y) => x.position - y.position);
    expect((await queue()).map((t) => t.id)).toEqual(["b", "a", "c"]);
    expect(rowText("a")).toBe("2. Task a (Queued)");
    await act(async () => {
      fireEvent.press(screen.getByTestId("task-cancel-c"));
    });
    expect(rowText("c")).toBe("3. Task c (Cancelled)");
    expect((await queue()).some((t) => t.state === "running")).toBe(false);
  });
});
