// The orchestrator's idle cost on a daemon (BUG-2213, FR-003a, SC-009) against the real stack: with
// the web client open and nothing changing, the daemon sees the orchestrator attach a bounded number
// of times (one watch), not once per poll; when the daemon goes away and comes back, the watch
// attaches again after a growing pause and the open page shows the daemon's data again with no
// reload. The attaches are the `client attached to daemon` lines of the daemon's log. Chromium,
// Firefox and WebKit (playwright.stack.config.ts).
import { type Page } from "@playwright/test";
import { expect, test, chooseLocalSignIn } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

let stack: Stack;

test.beforeAll(async () => {
  stack = await startStack(undefined, { daemonOptional: true });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

const seeded = (page: Page) => page.getByTestId("session-row").filter({ hasText: "Fix the login bug" });

test("an open, idle page costs the daemon a bounded number of attaches, and a lost daemon is watched again", async ({ page }) => {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await chooseLocalSignIn(page);
  await expect(seeded(page)).toBeVisible({ timeout: 60_000 });
  const settled = stack.attaches().length;

  // Idle: before the fix the orchestrator attached to the daemon about once a second (BUG-2213).
  await page.waitForTimeout(25_000);
  const idle = stack.attaches().slice(settled);
  expect(idle.length, `attaches while idle:\n${idle.map((a) => a.line).join("\n")}`).toBeLessThanOrEqual(3);
  expect(idle.filter((a) => a.build === "orchestrator-list")).toHaveLength(0);
  await expect(seeded(page)).toBeVisible();

  // A forced drop: only the daemon stops, then comes back. The page keeps its data (marked
  // offline, or last known) and then follows the daemon again, with no reload. The stack's daemon
  // is orchestrated and has confirmed both migration steps, so it is stateless (#2126 M9, FR-023):
  // the restarted process keeps no catalog, so the orchestrator lists the project it placed on the
  // daemon again, and the seeded sessions do not come back with it.
  await page.evaluate(() => ((globalThis as { __noReload?: boolean }).__noReload = true));
  const watches = () => stack.attaches().filter((a) => a.build === "orchestrator-watch").length;
  const beforeDrop = watches();
  await stack.stopDaemon();
  await page.waitForTimeout(3_000);
  stack.startDaemon();
  await expect.poll(() => watches(), { timeout: 60_000 }).toBeGreaterThan(beforeDrop);
  await expect(page.getByTestId("project-header").filter({ hasText: "demo" })).toBeVisible({ timeout: 60_000 });
  await expect(seeded(page)).toHaveCount(0);
  await expect(page.getByTestId("session-unreachable")).toHaveCount(0);
  expect(await page.evaluate(() => (globalThis as { __noReload?: boolean }).__noReload)).toBe(true);

  // After the reattach the daemon is quiet again: a few attaches (the watch, the daemon's own
  // dial-in), never one per second.
  const afterReattach = stack.attaches().length;
  await page.waitForTimeout(10_000);
  expect(stack.attaches().length - afterReattach).toBeLessThanOrEqual(2);
});
