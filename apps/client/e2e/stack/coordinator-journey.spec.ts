// #2778 M6 (T069; FR-051, SC-001): the whole coordinator journey against the real stack. The user
// creates and starts a coordinator and gives it a goal; the coordinator (its fake CLI) enqueues a
// task and starts it with `start_task`; the child appears; the worker (its fake CLI, from the task's
// brief) plans and asks; the coordinator escalates; the user answers on the page; the worker reports a
// PR and done, the coordinator reads that, the child keeps its PR and the worker is parked (#2814 M2). The user's own steps take under
// 60 s; waiting on the agents is not counted. Chromium, Firefox and WebKit
// (playwright.stack.config.ts).
import { join } from "node:path";
import { coordinator, say, signIn } from "./coordinatorSteps";
import { expect, test } from "./fixtures";
import { startStack, type Stack } from "./stackProcess";

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, {
    idp: true,
    pathFirst: join(__dirname, "fake-cli"),
  });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

test("FR-051: create, goal, task, start_task, child, PR, question, answer, done", async ({ page }) => {
  let userMs = 0;
  /** A step the user takes; its time counts toward the 60 s. */
  const user = async <T>(step: () => Promise<T>): Promise<T> => {
    const from = Date.now();
    try {
      return await step();
    } finally {
      userMs += Date.now() - from;
    }
  };

  await user(() => signIn(page, true));
  const project = await user(() => coordinator(page, "journey"));
  await user(() => say(page, "Goal: fix the login bug", "Echo: Goal"));

  // The coordinator enqueues a task whose brief plays the worker's run, then starts it.
  const ask = { subject: "Which base?", body: "main or next", options: ["main", "next"], request_id: "rq-journey-1" };
  const brief = `@tools ${JSON.stringify([
    ["record_plan", { plan: "Read the login form, then fix it." }],
    ["ask_coordinator", ask],
    ["@await", ask.request_id],
    ["report_pr", { number: 7 }],
    ["report_done", { outcome: "succeeded", body: "fixed", prs: [{ number: 7 }] }],
  ])}`;
  const made = await say(page, `@tool enqueue_task ${JSON.stringify({ project, title: "Fix login", brief })}`, "tool enqueue_task =>");
  const task = /"id"\s*:\s*"([0-9a-f-]{8,})"/.exec(made.split("tool enqueue_task =>").pop() ?? "")?.[1];
  expect(task, made).toBeTruthy();
  await say(page, `@tool start_task ${JSON.stringify({ task })}`, "tool start_task =>");

  // The child appears, then waits on the user once the coordinator escalates.
  const list = page.getByTestId("children-list");
  await expect(list.locator('[data-testid^="child-row-"]')).toHaveCount(1, { timeout: 30_000 });
  const column = (phase: string) => page.getByTestId("coordinator-board").locator(`[data-testid^="board-"][data-testid$="-${phase}"]`);
  // Planned, so past PLAN (#2814).
  await expect(column("implement")).toContainText("Blocked: its worker waits for an answer", { timeout: 60_000 });
  await say(page, `@tool escalate_question ${JSON.stringify({ request_id: ask.request_id })}`, "tool escalate_question");
  await expect(list).toContainText("waiting on you", { timeout: 30_000 });

  // The user answers; the worker resumes on the answer's pointer and reports done.
  const card = page.getByTestId(`question-${ask.request_id}`);
  await user(() => card.getByRole("button", { name: "Answer main" }).click());
  await expect(page.getByTestId(`question-answered-${ask.request_id}`)).toContainText("main");
  await expect(async () => {
    const said = await say(page, "@tool read_inbox {}", "tool read_inbox =>");
    expect(said.split("tool read_inbox =>").pop()).toContain('"succeeded"');
  }).toPass({ timeout: 60_000 });
  // Done, and its item waits in CI for checks that nobody can read here: a child is ready for review only
  // once its item is in REVIEW/SHIP (#2814, FR-025 as changed).
  await expect(list).toContainText("working");
  await expect(list.locator('[data-testid^="child-pr-"]').first()).toContainText("#7");
  // Its pull request cannot be read here, so it stays in CI, where it needs no worker (#2814, FR-030).
  await expect(column("ci")).toContainText("Fix login");
  await expect(column("ci")).toContainText("Its worker is parked until the task needs it", { timeout: 60_000 });

  expect(userMs, `the user's own steps took ${userMs} ms`).toBeLessThan(60_000);
});
