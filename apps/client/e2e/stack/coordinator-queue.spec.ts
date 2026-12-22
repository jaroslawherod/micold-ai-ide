// #2778 M5 (T058; US10; FR-060..FR-066): a coordinator's task queue against the real stack. The
// coordinator's fake CLI enqueues three tasks and starts one with `start_task`; with the start gate
// at one worker the next start is refused `no_capacity` and its task stays in TODO. The user moves a
// task up and cancels another on the board (#2814): nothing starts, and a second window of the same
// user sees the same board. Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { coordinator, say, signIn } from "./coordinatorSteps";
import { expect, test } from "./fixtures";
import { startStack, type Stack } from "./stackProcess";

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  // A worker needs more memory than the host has: the gate's cap is one worker (T056).
  stack = await startStack(undefined, {
    idp: true,
    pathFirst: join(__dirname, "fake-cli"),
    perUnitMib: 10_000_000,
  });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

/** Enqueue `title` on `project` through the coordinator's fake CLI; the task's id. */
async function enqueue(page: Page, project: string, title: string, after?: string): Promise<string> {
  const args = { project, title, brief: "hello", ...(after ? { after } : {}) };
  const transcript = await say(page, `@tool enqueue_task ${JSON.stringify(args)}`, "tool enqueue_task =>");
  const results = transcript.split("tool enqueue_task =>");
  const id = /"id"\s*:\s*"([0-9a-f-]{8,})"/.exec(results[results.length - 1] ?? "")?.[1];
  if (!id) throw new Error(`no task id in: ${results[results.length - 1]}`);
  return id;
}

/** A column of the page's one board; its test id ends with the phase. */
const column = (page: Page, phase: string) => page.getByTestId("coordinator-board").locator(`[data-testid^="board-"][data-testid$="-${phase}"]`);

/** The ids of the tasks in TODO, top first, as the page shows them. */
const order = (page: Page): Promise<string[]> =>
  column(page, "todo")
    .locator('[data-testid^="task-title-"]')
    .evaluateAll((rows) => rows.map((r) => (r.getAttribute("data-testid") ?? "").replace("task-title-", "")));

test("US10: the coordinator enqueues and starts within capacity; the user reorders and cancels; nothing starts by itself", async ({
  page,
  browser,
}) => {
  await signIn(page, true);
  const project = await coordinator(page, "queue-lead");
  const alpha = await enqueue(page, project, "alpha");
  const beta = await enqueue(page, project, "beta");
  const gamma = await enqueue(page, project, "gamma", alpha);
  // FR-064: each task is a row within 5 s, in queue order, by the feed.
  await expect.poll(() => order(page), { timeout: 5_000 }).toEqual([alpha, beta, gamma]);
  await expect(page.getByTestId(`task-wait-${gamma}`)).toContainText("alpha");

  // FR-062: start_task starts one worker; the gate's cap refuses the next, which stays in TODO.
  await say(page, `@tool start_task ${JSON.stringify({ task: alpha })}`, "tool start_task =>");
  await expect(column(page, "plan").getByTestId(`task-${alpha}`)).toBeVisible({ timeout: 30_000 });
  await expect(column(page, "plan-count")).toHaveText("1/3");
  const refused = await say(page, `@tool start_task ${JSON.stringify({ task: beta })}`, "tool start_task refused");
  expect(refused.split("tool start_task refused").pop()).toContain("no host has room");
  await expect(column(page, "todo").getByTestId(`task-${beta}`)).toBeVisible();
  const children = page.getByTestId("children-list").locator('[data-testid^="child-row-"]');
  await expect(children).toHaveCount(1);

  // FR-065: the user moves gamma above beta and cancels beta; neither starts anything.
  await page.getByTestId(`task-up-${gamma}`).click();
  await expect.poll(() => order(page), { timeout: 5_000 }).toEqual([gamma, beta]);
  await page.getByTestId(`task-cancel-${beta}`).click();
  await expect.poll(() => order(page), { timeout: 5_000 }).toEqual([gamma]);
  await page.getByRole("button", { name: "Show Done" }).click();
  await expect(page.getByTestId(`task-ending-${beta}`)).toHaveText("Cancelled");
  await expect(column(page, "plan-count")).toHaveText("1/3");
  await expect(children).toHaveCount(1);

  // A second window of the same user sees the same board without a reload.
  const context = await browser.newContext();
  const other = await context.newPage();
  await signIn(other, false);
  await other.getByTestId("coordinator-row-queue-lead").click();
  await expect.poll(() => order(other), { timeout: 30_000 }).toEqual([gamma]);
  await expect(column(other, "plan-count")).toHaveText("1/3");
  await expect(column(other, "done-count")).toHaveText("1");
  await context.close();
});
