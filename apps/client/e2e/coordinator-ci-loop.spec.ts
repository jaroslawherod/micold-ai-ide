// #2814 US3, US4 scenarios 13 to 16 (T033): what the board shows and offers while checks fail, items come
// back, bounce and block, and dependents pause, against the fake backend that
// `packages/protocol/tests/mockBoardContract.test.ts` holds to the orchestrator's answers. That the
// runtime does these moves is `coordinator/board.rs` in `micold-e2e`.
import { expect, test, type Page } from "@playwright/test";
import { boardColumn, boardTask, createCoordinator, provisionMock, pushChange, signIn } from "./helpers";

const item = (page: Page, phase: string, id: string) => page.getByTestId(boardColumn(phase)).getByTestId(`task-${id}`);
const count = (page: Page, phase: string) => page.getByTestId(`${boardColumn(phase)}-count`);

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signIn(page);
  await createCoordinator(page, "loop-c");
  await page.getByTestId("coordinator-tab-kanban").click();
});

test("failed checks bring an item back with its count until the third blocks it; the answer clears it", async ({ page }) => {
  await pushChange(page, boardTask("a", "ci", 0, { unit: "u1", parked: true, waiting: { cause: "checks" } }));
  await expect(item(page, "ci", "a")).toContainText("Its worker is parked until the task needs it");
  await expect(page.getByTestId("task-bounces-a")).toHaveCount(0);
  await pushChange(page, boardTask("a", "implement", 0, { unit: "u1", bounces: 1 }));
  await expect(item(page, "implement", "a")).toContainText("Sent back by failed checks: 1/3");
  await expect(page.getByTestId("task-parked-a")).toHaveCount(0);
  await pushChange(page, boardTask("a", "implement", 0, { unit: "u1", bounces: 3, parked: true, blocks: [{ cause: "bounce_limit" }] }));
  await expect(page.getByTestId("task-bounces-a")).toContainText("3/3");
  await expect(page.getByTestId("task-block-a-bounce_limit")).toContainText("Blocked: its checks failed too often");
  await expect(count(page, "implement")).toHaveText("1/2");
  await pushChange(page, boardTask("a", "implement", 0, { unit: "u1" }));
  await expect(page.getByTestId("task-block-a-bounce_limit")).toHaveCount(0);
  await expect(page.getByTestId("task-bounces-a")).toHaveCount(0);
});

test("a return may stand above the limit; the next waits in its column, marked", async ({ page }) => {
  for (const [at, id] of ["a", "b", "c"].entries()) await pushChange(page, boardTask(id, "implement", at, id === "c" ? { bounces: 1 } : {}));
  await pushChange(page, boardTask("d", "ci", 3, { returning: true, parked: true, waiting: { cause: "phase", phase: "implement" } }));
  await expect(count(page, "implement")).toHaveText("3/2");
  await expect(page.getByTestId(`${boardColumn("implement")}-mark`)).toContainText("Over the limit");
  await expect(item(page, "ci", "d")).toContainText("Returning");
  await expect(item(page, "ci", "d")).toContainText("Paused: waits for a free place in Implement");
});

test("an item with no room on its machine, and every cause that needs the user, say so", async ({ page }) => {
  await pushChange(page, boardTask("m", "implement", 0, { waiting: { cause: "machine" } }));
  await expect(page.getByTestId("task-wait-m")).toContainText("Paused: waits for room on its machine");
  const causes = {
    worker_failed: "Blocked: its worker failed",
    worker_stopped: "Blocked: its worker stopped",
    workspace_lost: "Blocked: its workspace is gone",
    pr_closed: "Blocked: its pull request was closed without a merge",
  };
  for (const [cause, text] of Object.entries(causes)) {
    await pushChange(page, boardTask("w", "implement", 1, { blocks: [{ cause }] }));
    await expect(page.getByTestId(`task-block-w-${cause}`)).toContainText(text);
  }
  await expect(page.getByRole("button", { name: /^Remove the dependency/ })).toHaveCount(0);
});

test("a dependent pauses without a slot while its dependency is open, and goes on after it", async ({ page }) => {
  await pushChange(page, boardTask("a", "ci", 0, { waiting: { cause: "checks" } }));
  await pushChange(page, boardTask("b", "ci", 1, { after: "a", holds_slot: false, parked: true, waiting: { cause: "dependency" } }));
  await expect(item(page, "ci", "b")).toContainText("Paused: waits for task a");
  await expect(count(page, "ci")).toHaveText("1/6");
  await expect(page.getByTestId(`${boardColumn("ci")}-paused`)).toHaveText("1 paused");
  await expect(page.getByTestId("task-dependency-b")).toHaveCount(0);
  await pushChange(page, boardTask("a", "review_ship", 0));
  await pushChange(page, boardTask("b", "review_ship", 1, { after: "a" }));
  await expect(count(page, "review_ship")).toHaveText("2/10");
  await expect(page.getByTestId("task-wait-b")).toHaveCount(0);
});

test("the user frees a task that its dependency blocks, with the keyboard; a viewer cannot", async ({ page }) => {
  await pushChange(page, boardTask("a", "failed", 0, { holds_slot: false }));
  for (const [at, id] of ["b", "c"].entries()) await pushChange(page, boardTask(id, "ci", at + 1, { after: "a", blocks: [{ cause: "dependency" }] }));
  await expect(page.getByTestId("task-block-b-dependency")).toContainText("Blocked: the task it waits for did not succeed");
  await page.getByRole("button", { name: "Remove the dependency of task b" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("task-block-b-dependency")).toHaveCount(0);
  await expect(item(page, "ci", "b")).toBeVisible();
  await expect(page.getByTestId("task-dependency-c")).toBeVisible();
  await provisionMock(page, "setRole", "viewer");
  await expect(page.getByTestId("task-dependency-c")).toHaveCount(0);
  await expect(page.getByTestId("task-block-c-dependency")).toBeVisible();
});
