// #3001: stop a running turn, correct the messages that wait, release a queue on hold and read a cut
// permission request whole, against the mock. Each page has its own mock, so a case with two windows gives
// both the same push; crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs proves that a change
// in one window reaches the other.
import { expect, test, type Page } from "@playwright/test";
import { queueControl, signIn } from "./helpers";

const SESSION = "d1-p1-l1-s1";
const mock = (page: Page, fn: string, ...args: unknown[]) =>
  page.evaluate(([f, a]) => (globalThis as unknown as { __micoldMock: Record<string, (...x: unknown[]) => unknown> }).__micoldMock[f as string]!(...(a as unknown[])), [fn, args] as const);
const waits = (id: number, text: string, ...names: string[]) => ({ id, text, pictures: names.map((name) => ({ name, size: 3 })) });
const busy = (stop = "none") => ({ phase: "busy", turn: 7, stop });
const IDLE = { phase: "idle" };
const push = (page: Page, turn: object, hold = false, ...queue: object[]) => mock(page, "setSessionInput", SESSION, { turn, hold, queue });
const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true });
const prompt = (page: Page) => page.getByLabel("Prompt", { exact: true });

async function open(page: Page, role?: "viewer"): Promise<void> {
  await signIn(page);
  if (role) await mock(page, "setRole", role);
  if ((page.viewportSize()?.width ?? 1280) < 600) await page.getByTestId("nav-toggle").click();
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("transcript-scroll")).toBeVisible();
}
/** Gives the control the focus and presses Enter, as a keyboard user does. */
async function byKeyboard(page: Page, name: string | RegExp): Promise<void> {
  await button(page, name).focus();
  await page.keyboard.press("Enter");
}
/** The same for a control of a waiting message, which a narrow card has in the row's menu. */
async function onRow(page: Page, name: string): Promise<void> {
  await (await queueControl(page, name)).focus();
  await page.keyboard.press("Enter");
}

for (const width of [1280, 390]) {
  test.describe(`at ${width} px`, () => {
    test.use({ viewport: { width, height: 800 } });

    test("stops a turn by keyboard, and the transcript says so", async ({ page }) => {
      await open(page);
      await expect(button(page, "Stop")).toHaveCount(0);
      await push(page, busy());
      await byKeyboard(page, "Stop");
      await expect(page.getByText("The turn was stopped before it finished.")).toBeVisible();
      await expect(button(page, "Stop")).toHaveCount(0);
      await expect(prompt(page)).toBeFocused();
      await expect(prompt(page)).toBeInViewport({ ratio: 1 });
    });

    // Where the focus goes back to: the edit, or the menu that has it.
    const edits = (text: string) => `${width < 600 ? "More actions" : "Edit message"}: ${text}`;

    test("edits, removes and takes back by keyboard, the focus staying where the user was", async ({ page }) => {
      await open(page);
      await push(page, busy(), false, waits(1, "first", "a.png", "b.png"), waits(2, "second"), waits(3, "third"));
      await onRow(page, "Edit message: first");
      const field = page.getByLabel("Waiting message");
      await expect(field).toBeFocused();
      await expect(button(page, "Save")).toBeInViewport({ ratio: 1 });
      await field.fill("better");
      await button(page, "Remove a.png").click();
      await byKeyboard(page, "Save");
      await expect(page.getByTestId("queue-row").first()).toContainText("better");
      await expect(page.getByTestId("queue-row").first()).not.toContainText("a.png");
      await expect(button(page, edits("better"))).toBeFocused();
      await onRow(page, "Remove message: second");
      await button(page, "Remove").click();
      await expect(page.getByTestId("queue-row")).toHaveCount(2);
      await expect(button(page, edits("third"))).toBeFocused();
      await onRow(page, "Take back into the prompt: better");
      await expect(prompt(page)).toHaveValue("better");
      await expect(prompt(page)).toBeFocused();
      await expect(page.getByTestId("composer-picture")).toHaveText(/b\.png/);
      await expect(await queueControl(page, "Take back into the prompt: third")).toBeDisabled();
    });

    test("brings the form of a message below the first one into view, with its Save", async ({ page }) => {
      await open(page);
      await push(page, busy(), false, waits(1, "first", "a.png"), waits(2, "second", "b.png"), waits(3, "third"));
      await onRow(page, "Edit message: second");
      await expect(button(page, "Save")).toBeInViewport({ ratio: 1 });
    });

    test("says that a queue is on hold and sends it", async ({ page }) => {
      await open(page);
      await push(page, IDLE, true, waits(1, "first"), waits(2, "second"));
      await expect(page.getByText("On hold")).toBeVisible();
      await byKeyboard(page, "Send queued");
      await expect(page.getByTestId("queue-card")).toHaveCount(0);
      await expect(prompt(page)).toBeFocused();
      await expect(page.getByTestId("transcript-scroll")).toContainText("Echo: second");
    });

    test("reads a cut input of 1 MB to its last character, and keeps the note", async ({ page }) => {
      await open(page);
      const input = `${"x".repeat(1_000_000)}THE END`;
      await mock(page, "askPermission", SESSION, { tool: "Write", input, cutAt: 200 });
      await page.getByTestId("permission-message").fill("my note");
      await byKeyboard(page, "Show all of it");
      const whole = page.getByTestId("permission-full-input");
      await expect(whole).toHaveValue(input);
      await expect(whole).toBeFocused();
      await expect(whole).toHaveJSProperty("readOnly", true);
      expect((await whole.boundingBox())!.height).toBeGreaterThan(200);
      await page.keyboard.press("Control+End");
      expect(await whole.evaluate((n) => n.scrollHeight > n.clientHeight)).toBe(true);
      await expect(page.getByTestId("permission-full-close")).toBeInViewport({ ratio: 1 });
      await page.keyboard.press("Escape");
      await expect(whole).toHaveCount(0);
      await expect(button(page, "Show all of it")).toBeFocused();
      await expect(page.getByTestId("permission-message")).toHaveValue("my note");
      await button(page, "Allow").click();
      await expect(page.getByTestId("permission-resolution")).toHaveText("Allowed.");
      await expect(button(page, "Show all of it")).toHaveCount(0);
    });
  });
}

test("says Stopping… within a second, and what to do when the turn does not stop", async ({ page }) => {
  await open(page);
  await mock(page, "ignoreStops");
  await push(page, busy(), false, waits(1, "first"));
  await button(page, "Stop").click();
  await expect(page.getByText("Stopping…")).toBeVisible({ timeout: 1000 });
  await push(page, busy("overdue"), false, waits(1, "first"));
  await expect(page.getByText("The turn has not stopped yet.")).toBeVisible();
  await expect(button(page, "Stop again")).toBeEnabled();
  await button(page, "Stop the session").click();
  await expect(page.getByText("The turn has not stopped yet.")).toHaveCount(0);
  await expect(page.getByText("The agent is not running, so these cannot be sent yet. Send a message to start it again.")).toBeVisible();
  await expect(button(page, "Send queued")).toHaveCount(0);
  await expect(page.getByTestId("queue-row")).toHaveCount(1);
  await expect(prompt(page)).toBeFocused();
});

test("a stop, a changed queue and its release show in both windows within a second", async ({ page, context }) => {
  const other = await context.newPage();
  await open(page);
  await other.goto("/");
  await other.getByRole("button", { name: /GitHub/ }).or(other.getByTestId("desk")).first().waitFor();
  if (await other.getByRole("button", { name: /GitHub/ }).isVisible()) await open(other);
  const both = [page, other];
  for (const p of both) await push(p, busy("asked"), false, waits(1, "first"));
  for (const p of both) await expect(p.getByText("Stopping…")).toBeVisible({ timeout: 1000 });
  for (const p of both) await push(p, IDLE, true, waits(1, "changed elsewhere"));
  for (const p of both) await expect(p.getByTestId("queue-row")).toContainText("changed elsewhere", { timeout: 1000 });
  for (const p of both) await expect(p.getByText("On hold")).toBeVisible();
  for (const p of both) await push(p, IDLE);
  for (const p of both) await expect(p.getByTestId("queue-card")).toHaveCount(0, { timeout: 1000 });
});

test("an edit of a message that was sent meanwhile is refused and keeps its text", async ({ page }) => {
  await open(page);
  await push(page, busy(), false, waits(1, "first"));
  await (await queueControl(page, "Edit message: first")).click();
  await page.getByLabel("Waiting message").fill("mine");
  await push(page, busy());
  await expect(page.getByText(/can no longer be edited/)).toBeVisible();
  await expect(page.getByLabel("Waiting message")).toHaveValue("mine");
  await button(page, "Discard").click();
  await expect(page.getByTestId("queue-card")).toHaveCount(0);
});

test("a request answered elsewhere keeps the input that is open", async ({ page }) => {
  await open(page);
  const id = await mock(page, "askPermission", SESSION, { tool: "Write", input: "abcdef".repeat(50), cutAt: 20 });
  await button(page, "Show all of it").click();
  await expect(page.getByTestId("permission-full-input")).toHaveValue("abcdef".repeat(50));
  await mock(page, "resolvePermission", SESSION, id, "denied");
  await expect(page.getByTestId("permission-resolution")).toBeAttached();
  await expect(page.getByTestId("permission-full-input")).toHaveValue("abcdef".repeat(50));
});

test("a reader sees the turn, the queue and a cut input, and can change none of them", async ({ page }) => {
  await open(page, "viewer");
  await push(page, busy("overdue"), true, waits(1, "first", "a.png"));
  await expect(page.getByText("The turn has not stopped yet.")).toBeVisible();
  await expect(page.getByTestId("queue-row")).toContainText("a.png");
  await expect(page.getByText("On hold")).toBeVisible();
  for (const name of [/^Stop/, /^Edit message/, /^Take back/, /^Remove message/, /^More actions/, /^Send now/, "Send all now", "Send queued"]) await expect(page.getByRole("button", { name })).toHaveCount(0);
  await mock(page, "askPermission", SESSION, { tool: "Write", input: "abcdef".repeat(50), cutAt: 20 });
  await button(page, "Show all of it").click();
  await expect(page.getByTestId("permission-full-input")).toHaveValue("abcdef".repeat(50));
});
