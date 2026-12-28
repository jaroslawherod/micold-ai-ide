// #2814 US3, US4 scenarios 13 to 16 (T033): what the board shows and offers while checks fail, items come
// back, bounce and block, and dependents pause, against the fake backend that
// `packages/protocol/tests/mockBoardContract.test.ts` holds to the orchestrator's answers. That the
// runtime does these moves is `coordinator/board.rs` in `micold-e2e`.
import { expect, test, type Page } from "@playwright/test";
import { boardColumn, boardTask, createCoordinator, enterTaskAction, provisionMock, pushChange, signInToDesk, taskAction } from "./helpers";

const item = (page: Page, phase: string, id: string) => page.getByTestId(boardColumn(phase)).getByTestId(`task-${id}`);
const count = (page: Page, phase: string) => page.getByTestId(`${boardColumn(phase)}-count`);

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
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
  await expect(await taskAction(page, "b", "hold")).toBeVisible();
  await expect(page.getByTestId("task-dependency-b")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await pushChange(page, boardTask("a", "review_ship", 0));
  await pushChange(page, boardTask("b", "review_ship", 1, { after: "a" }));
  await expect(count(page, "review_ship")).toHaveText("2/10");
  await expect(page.getByTestId("task-wait-b")).toHaveCount(0);
});

test("the user frees a task that its dependency blocks, with the keyboard; a viewer cannot", async ({ page }) => {
  await pushChange(page, boardTask("a", "failed", 0, { holds_slot: false }));
  for (const [at, id] of ["b", "c"].entries()) await pushChange(page, boardTask(id, "ci", at + 1, { after: "a", blocks: [{ cause: "dependency" }] }));
  await expect(page.getByTestId("task-block-b-dependency")).toContainText("Blocked: the task it waits for did not succeed");
  await enterTaskAction(page, "b", "dependency");
  await expect(page.getByTestId("task-block-b-dependency")).toHaveCount(0);
  await expect(item(page, "ci", "b")).toBeVisible();
  await expect(await taskAction(page, "c", "dependency")).toBeVisible();
  await page.keyboard.press("Escape");
  await provisionMock(page, "setRole", "viewer");
  await expect(page.getByTestId("task-dependency-c")).toHaveCount(0);
  await expect(page.getByTestId("task-block-c-dependency")).toBeVisible();
});

const limitQuestion = (request_id: string, over: Record<string, unknown> = {}) => ({
  kind: "upsert",
  entity: {
    type: "question",
    value: {
      request_id, coordinator: "coord-1", asker_session: "u1-s", asker_unit: "u1", subject: "task a: its checks failed 3 times", body: "Failed: build",
      options: ["Go on"], escalated: true, user_only: true, status: "pending", created_at: 1_700_000_000, ...over,
    },
  },
});
const blockedAtTheLimit = boardTask("a", "implement", 0, { unit: "u1", bounces: 3, blocks: [{ cause: "bounce_limit" }] });

// BUG-2936: the user answers where the coordinator talks to them.
test("the user answers the bounce limit's question on the chat, in their own words, and the item goes on", async ({ page }) => {
  await pushChange(page, blockedAtTheLimit);
  await pushChange(page, limitQuestion("rq-limit"));
  await pushChange(page, limitQuestion("rq-other", { user_only: undefined, subject: "Which base?", options: [] }));
  await page.getByTestId("coordinator-tab-chat").click();
  const card = page.getByTestId("coordinator-needs-you").getByTestId("question-rq-limit");
  await expect(card).toContainText("task a: its checks failed 3 times");
  await expect(card.getByRole("button", { name: "Answer Go on" })).toBeVisible();
  await expect(page.getByTestId("question-rq-other")).toBeVisible();
  await card.getByRole("button", { name: "Answer in your own words" }).click();
  await card.getByRole("textbox", { name: "Your answer" }).fill("Go on, but raise the timeout");
  await card.getByRole("button", { name: "Send answer" }).click();
  await expect(card).toHaveCount(0);
  const stored = await page.evaluate(() => (globalThis as unknown as { __micoldMock: { question(id: string): { answer?: string } } }).__micoldMock.question("rq-limit").answer);
  expect(stored).toBe("Go on, but raise the timeout");
  await expect(page.getByTestId("question-rq-other")).toBeVisible();
  await page.getByTestId("coordinator-tab-kanban").click();
  await expect(item(page, "implement", "a")).toBeVisible();
  await expect(page.getByTestId("task-block-a-bounce_limit")).toHaveCount(0);
  await expect(page.getByTestId("task-bounces-a")).toHaveCount(0);
});

test("Needs you offers Go on and free text for it on every tab; green checks take the question away", async ({ page }) => {
  await pushChange(page, limitQuestion("rq-limit"));
  // The board starts without the right column (3069 FR-202).
  await page.getByTestId("desk-side-toggle").click();
  const card = page.getByTestId("question-rq-limit");
  await expect(card.getByRole("button", { name: "Answer Go on" })).toBeVisible();
  await card.getByRole("button", { name: "Answer in your own words" }).click();
  await expect(card.getByRole("textbox", { name: "Your answer" })).toBeVisible();
  await pushChange(page, limitQuestion("rq-limit", { status: "dismissed" }));
  await expect(card).toHaveCount(0);
  await expect(page.getByTestId("needs-you-empty")).toBeVisible();
});

for (const [width, height] of [[1280, 900], [390, 700]] as const) {
  test(`a long failure summary scrolls in its own part of the desk at ${width}x${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await pushChange(page, limitQuestion("rq-limit", { body: Array.from({ length: 80 }, (_, n) => `line ${n} of the failure`).join("\n") }));
    const wide = width >= 600;
    // Wide: the right column. Phone: the first item's area, at most 35 % of the window.
    if (wide) await page.getByTestId("coordinator-tab-chat").click();
    const region = page.getByTestId(wide ? "desk-side" : "desk-item-area");
    await expect(region).toBeVisible();
    const box = await region.evaluate((e) => ({ shown: e.clientHeight, all: e.scrollHeight, page: document.documentElement.scrollHeight }));
    // Wide: what is left under the desk's bar, and no more.
    const top = (await region.boundingBox())!.y;
    if (wide) expect(top).toBeGreaterThan(0);
    expect(box.shown).toBeLessThanOrEqual(wide ? height - top : height * 0.35 + 1);
    await expect(page.getByTestId("coordinator-composer-disabled").or(page.getByLabel("Prompt", { exact: true }))).toBeInViewport();
    expect(box.all).toBeGreaterThan(box.shown);
    expect(box.page).toBeLessThanOrEqual(height);
    await region.getByRole("button", { name: "Answer Go on" }).click();
    await expect(page.getByTestId("question-rq-limit")).toHaveCount(0);
  });
}
