// A terminal session end to end against the real stack (#2061 T028): SC-001 (start, `echo hello`,
// end, under 30 s), SC-003 (the session follows a window resize) and US1-3 (a reload shows the
// retained scrollback, then live output). Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { type Page } from "@playwright/test";
import { expect, test, chooseLocalSignIn } from "./fixtures";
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
  await chooseLocalSignIn(page);
  await expect(page.getByTestId("sidebar")).toBeVisible();
}

const screenText = (page: Page) => page.locator(".xterm-rows");

/** Starts a Terminal session from the dialog; returns its name as the header shows it. */
async function startTerminal(page: Page): Promise<string> {
  await page.getByTestId("new-session-fab").click();
  const dialog = page.getByTestId("new-session-dialog");
  await dialog.getByTestId("new-session-next").click();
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
  // End session is in the header's overflow menu (2174 M3b).
  await page.getByTestId("session-menu").click();
  await page.getByTestId("end-session-action").click();
  await page.getByTestId("end-session-dialog").getByRole("button", { name: "End session" }).click();
  await expect(page.getByTestId("session-row").filter({ hasText: name })).toHaveCount(0, { timeout: 10_000 });
}

test("SC-001: start a terminal, run echo hello, end it, in under 30 s", async ({ page }) => {
  await signIn(page);
  await expect(page.getByTestId("new-session-fab")).toBeVisible({ timeout: 60_000 });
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

// #2061 T041 (M2): SC-004, SC-002, Edge *Concurrency*, rename and paste.

type XtermProbe = { buffer: { active: { length: number; baseY: number; cursorY: number; getLine(i: number): { translateToString(trim: boolean): string } | undefined } } };

/** Every line of the shown terminal's buffer, scrollback included. */
async function bufferLines(page: Page): Promise<string[]> {
  return page.locator('[data-testid="terminal-view"]:not([aria-hidden="true"]) [data-testid="terminal-screen"]').evaluate((el) => {
    const term = (el as unknown as { xterm: XtermProbe }).xterm;
    const out: string[] = [];
    for (let i = 0; i < term.buffer.active.length; i++) out.push(term.buffer.active.getLine(i)?.translateToString(true) ?? "");
    return out;
  });
}

/** Opens the session named `name` from the sidebar. */
async function openSession(page: Page, name: string): Promise<void> {
  await page.getByTestId("session-row").filter({ hasText: name }).click({ timeout: 60_000 });
  await expect(page.getByTestId("session-title")).toHaveText(name);
}

/** Drops the page's API socket once, server side: the client reconnects by itself. */
async function dropSocketOnce(page: Page): Promise<() => void> {
  let close: () => void = () => undefined;
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    ws.connectToServer();
    close = () => void ws.close({ code: 1012, reason: "test" });
  });
  return () => close();
}

/** The numbered records on screen are contiguous from the first one: none repeated or missing. */
function assertContiguous(lines: string[], last: number): void {
  const records = lines.flatMap((l) => (/^R(\d{5})$/.exec(l.trim()) ? [Number(l.trim().slice(1))] : []));
  expect(records.length).toBeGreaterThan(0);
  const first = records[0]!;
  expect(records).toEqual(Array.from({ length: last - first + 1 }, (_, i) => first + i));
}

test("SC-004: a marker stream attached mid-stream and after a forced reconnect has no repeat and no hole", async ({ page, context }) => {
  const drop = await dropSocketOnce(page);
  await signIn(page);
  const name = await startTerminal(page);
  const watcher = await context.newPage();
  await run(page, "clear; for i in $(seq 1 600); do printf 'R%05d\\n' $i; sleep 0.005; done; echo stream-done");
  await expect.poll(async () => (await bufferLines(page)).some((l) => l.startsWith("R0010")), { timeout: 10_000 }).toBe(true);
  // Mid-stream attach in a second tab, then a forced reconnect of the first.
  await signIn(watcher);
  await openSession(watcher, name);
  drop();
  await expect(page.getByTestId("terminal-status")).toBeHidden({ timeout: 20_000 });
  for (const p of [page, watcher]) {
    await expect.poll(async () => (await bufferLines(p)).some((l) => l.trim() === "stream-done"), { timeout: 30_000 }).toBe(true);
    assertContiguous(await bufferLines(p), 600);
  }
  await watcher.close();
  await endOpenSession(page, name);
});

test("SC-002: 200 keystrokes echo within 100 ms at the 95th percentile", async ({ page }) => {
  await signIn(page);
  const name = await startTerminal(page);
  await run(page, "clear; cat");
  await page.waitForTimeout(500);
  const cursorLine = () =>
    page.locator('[data-testid="terminal-screen"]').evaluate((el) => {
      const b = (el as unknown as { xterm: XtermProbe }).xterm.buffer.active;
      return b.getLine(b.baseY + b.cursorY)?.translateToString(true) ?? "";
    });
  const times: number[] = [];
  for (let i = 0; i < 200; i++) {
    if (i % 50 === 0) {
      await page.keyboard.press("Enter");
      await expect.poll(async () => (await cursorLine()).length).toBe(0);
    }
    const before = (await cursorLine()).length;
    const t0 = performance.now();
    await page.keyboard.press(String.fromCharCode(97 + (i % 26)));
    await page.waitForFunction(
      (n) => {
        const el = document.querySelector('[data-testid="terminal-screen"]') as unknown as { xterm: XtermProbe };
        const b = el.xterm.buffer.active;
        return (b.getLine(b.baseY + b.cursorY)?.translateToString(true) ?? "").length > n;
      },
      before,
      { polling: 1 },
    );
    times.push(performance.now() - t0);
  }
  times.sort((a, b) => a - b);
  expect(times[Math.ceil(times.length * 0.95) - 1]).toBeLessThan(100);
  await page.keyboard.press("Control+C");
  await endOpenSession(page, name);
});

test("Edge Concurrency: two tabs on one session both see output and both see it end", async ({ page, context }) => {
  await signIn(page);
  const name = await startTerminal(page);
  const other = await context.newPage();
  await signIn(other);
  await openSession(other, name);
  await run(page, "echo from-one");
  await run(other, "echo from-two");
  for (const p of [page, other]) {
    await expect(screenText(p)).toContainText(/from-one[\s\S]*from-one/, { timeout: 10_000 });
    await expect(screenText(p)).toContainText(/from-two[\s\S]*from-two/, { timeout: 10_000 });
  }
  await run(page, "exit 0");
  for (const p of [page, other]) await expect(p.getByTestId("terminal-status")).toContainText("Session ended", { timeout: 10_000 });
  await other.close();
  await endOpenSession(page, name);
});

test("FR-013 and US1-5: rename a session, clear its name, and paste into it", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("new-session-fab").click();
  const dialog = page.getByTestId("new-session-dialog");
  await dialog.getByRole("radio", { name: /feature/ }).click({ timeout: 60_000 });
  await dialog.getByTestId("new-session-next").click();
  await dialog.getByRole("radio", { name: "Terminal" }).click();
  await dialog.getByRole("button", { name: "Start" }).click();
  await expect(page.getByTestId("terminal-view")).toBeVisible({ timeout: 10_000 });

  await page.getByTestId("session-menu").click();
  await page.getByTestId("rename-session-action").click();
  await page.getByTestId("rename-session-field").fill("e2e renamed");
  await page.getByTestId("rename-session-dialog").getByRole("button", { name: "Rename worktree" }).click();
  await expect(page.getByTestId("session-title")).toHaveText("e2e renamed", { timeout: 10_000 });
  // A feature session gets its own worktree, collapsed by default: the filter reveals its row.
  await page.getByTestId("sidebar-filter").fill("e2e renamed");
  await expect(page.getByTestId("session-row").filter({ hasText: "e2e renamed" }).first()).toBeVisible();
  await page.getByTestId("sidebar-filter").fill("");

  // A paste reaches the session as one write: both lines run.
  await page.getByTestId("terminal-screen").click();
  await page.locator(".xterm-helper-textarea").evaluate((el) => {
    const data = new DataTransfer();
    data.setData("text/plain", "echo pasted-$((1+1))\necho pasted-$((2+1))\n");
    // Firefox drops clipboardData given to a constructed ClipboardEvent: set it on the event instead.
    const event = new ClipboardEvent("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(event, "clipboardData", { value: data });
    el.dispatchEvent(event);
  });
  // Bash turns on bracketed paste (mode 2004): the paste lands in the line as one block and waits
  // for Enter, as in a desktop terminal; Enter then runs both lines.
  await expect(screenText(page)).toContainText("echo pasted-$((2+1))", { timeout: 10_000 });
  await page.keyboard.press("Enter");
  await expect(screenText(page)).toContainText("pasted-2", { timeout: 10_000 });
  await expect(screenText(page)).toContainText("pasted-3", { timeout: 10_000 });

  await page.getByTestId("session-menu").click();
  await page.getByTestId("rename-session-action").click();
  await page.getByTestId("rename-session-field").fill("");
  await page.getByTestId("rename-session-dialog").getByRole("button", { name: "Rename worktree" }).click();
  await expect(page.getByTestId("session-title")).not.toHaveText("e2e renamed", { timeout: 10_000 });
  await endOpenSession(page, (await page.getByTestId("session-title").textContent()) ?? "");
});
