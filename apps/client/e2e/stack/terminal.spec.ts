// A terminal session end to end against the real stack (#2061 T028): SC-001 (start, `echo hello`,
// end, under 30 s), SC-003 (the session follows a window resize) and US1-3 (a reload shows the
// retained scrollback, then live output). Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { expect, test, type Page } from "@playwright/test";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

let stack: Stack;

test.beforeAll(async () => {
  stack = await startStack();
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

async function signIn(page: Page): Promise<void> {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await page.getByRole("button", { name: /Local orchestrator/ }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible();
}

const screenText = (page: Page) => page.locator(".xterm-rows");

/** Starts a Terminal session from the dialog; returns its name as the header shows it. */
async function startTerminal(page: Page): Promise<string> {
  await page.getByRole("button", { name: "New session" }).click();
  const dialog = page.getByTestId("new-session-dialog");
  await expect(dialog.getByRole("radio", { name: "Terminal" })).toBeVisible({ timeout: 60_000 });
  await dialog.getByRole("radio", { name: "Terminal" }).click();
  await dialog.getByRole("button", { name: "Start" }).click();
  await expect(page.getByTestId("terminal-view")).toBeVisible({ timeout: 10_000 });
  return (await page.getByTestId("session-title").textContent()) ?? "";
}

async function run(page: Page, command: string): Promise<void> {
  await page.getByTestId("terminal-screen").click();
  await page.keyboard.type(command);
  await page.keyboard.press("Enter");
}

async function endOpenSession(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: "End session" }).click();
  await page.getByTestId("end-session-dialog").getByRole("button", { name: "End session" }).click();
  await expect(page.getByTestId("session-row").filter({ hasText: name })).toHaveCount(0, { timeout: 10_000 });
}

test("SC-001: start a terminal, run echo hello, end it, in under 30 s", async ({ page }) => {
  await signIn(page);
  await expect(page.getByRole("button", { name: "New session" })).toBeVisible({ timeout: 60_000 });
  const start = Date.now();
  const name = await startTerminal(page);
  await run(page, "echo hello");
  await expect(screenText(page)).toContainText(/hello[\s\S]*hello/, { timeout: 10_000 });
  await endOpenSession(page, name);
  expect(Date.now() - start).toBeLessThan(30_000);
});

test("SC-003: the session is told the new size when the window resizes", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  const name = await startTerminal(page);
  await run(page, "clear; stty size");
  await expect(screenText(page)).toContainText(/^\d+ \d+/m, { timeout: 10_000 });
  const before = (await screenText(page).textContent())!.match(/(\d+) (\d+)/)![0];
  await page.setViewportSize({ width: 900, height: 600 });
  await run(page, "clear; stty size");
  await expect.poll(async () => (await screenText(page).textContent())!.match(/(\d+) (\d+)/)?.[0], { timeout: 10_000 }).not.toBe(before);
  await endOpenSession(page, name);
});

test("US1-3: a reload shows the scrollback, then live output", async ({ page }) => {
  await signIn(page);
  const name = await startTerminal(page);
  await run(page, "echo before-reload");
  await expect(screenText(page)).toContainText(/before-reload[\s\S]*before-reload/, { timeout: 10_000 });
  await page.reload();
  await signIn(page);
  await page.getByTestId("session-row").filter({ hasText: name }).click({ timeout: 60_000 });
  await expect(screenText(page)).toContainText("before-reload", { timeout: 10_000 });
  await run(page, "echo after-reload");
  await expect(screenText(page)).toContainText(/after-reload[\s\S]*after-reload/, { timeout: 10_000 });
  await endOpenSession(page, name);
});
