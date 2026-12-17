// A viewer reads but changes nothing, end to end on the real stack (#1736 US1, US3, Constitution I):
// the owner signs in through the fake provider and starts a session (the stand-in `claude` of
// fake-cli); a second browser context signs in as an invited viewer and opens it. The viewer's view
// has the live transcript and no composer or changing control; the owner's has them; a role change
// shows or hides them in place. The server's refusal is covered by `ws_viewer.rs`. Chromium, Firefox
// and WebKit (playwright.stack.config.ts).
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { pickFromComposerMenu } from "../helpers";
import { asIdentity, expect, invite, setRole, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const OWNER = { id: 5149, login: "olga", sub: "g-olga", email: "olga@example.test" };
const VIEWER = { id: 5150, login: "vera", sub: "g-vera", email: "vera@example.test" };

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, { idp: true, pathFirst: join(__dirname, "fake-cli") });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

/** Signs `page` in through the fake provider as `who`, carrying an invite of `role` (an `idp: true` stack has no local sign-in). */
async function signInAs(page: Page, who: typeof VIEWER, role: string): Promise<void> {
  await asIdentity(who);
  await page.goto(`${WEB}/`);
  await expect(page).toHaveURL(/\/sign-in/);
  await page.goto(`${page.url()}${page.url().includes("?") ? "&" : "?"}invite=${encodeURIComponent(await invite(role))}`);
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
}

/** Starts a structured Claude Code session as the owner; returns its name as the header shows it. */
async function startStructured(page: Page): Promise<string> {
  await signInAs(page, OWNER, "owner");
  await expect(page.getByTestId("new-session-fab")).toBeVisible({ timeout: 60_000 });
  await page.getByTestId("new-session-fab").click();
  const dialog = page.getByTestId("new-session-dialog");
  await dialog.getByTestId("new-session-next").click();
  await dialog.getByRole("radio", { name: "claude_code" }).click({ timeout: 60_000 });
  await dialog.getByRole("button", { name: "Start" }).click();
  await expect(page.getByTestId("transcript-view")).toBeVisible({ timeout: 30_000 });
  return (await page.getByTestId("session-title").textContent()) ?? "";
}

/** Starts a Terminal session from the signed-in owner's dialog. */
async function startTerminal(page: Page): Promise<void> {
  await page.getByTestId("new-session-fab").click();
  const dialog = page.getByTestId("new-session-dialog");
  await dialog.getByTestId("new-session-next").click();
  await dialog.getByRole("radio", { name: "Terminal" }).click({ timeout: 60_000 });
  await dialog.getByRole("button", { name: "Start" }).click();
  await expect(page.getByTestId("terminal-view")).toBeVisible({ timeout: 30_000 });
}

/** The id of the session open in `page`, read from its `?session=` address; waits until it is not `previous`. */
async function openSessionId(page: Page, previous?: string): Promise<string> {
  const current = () => new URL(page.url()).searchParams.get("session") ?? undefined;
  await expect.poll(current, { timeout: 30_000 }).not.toBe(previous);
  await expect.poll(current, { timeout: 30_000 }).toBeTruthy();
  return current()!;
}

/**
 * Opens session `id` in `page` by its address. A structured and a terminal session both show as
 * "Untitled session", so a row click by name cannot tell them apart (#2611).
 */
async function openById(page: Page, id: string, shown: "transcript-view" | "read-only-notice"): Promise<void> {
  await page.goto(`${WEB}/?session=${encodeURIComponent(id)}`);
  await expect(page.getByTestId(shown)).toBeVisible({ timeout: 30_000 });
}

/**
 * Signs `page` in through the fake provider as an invited viewer and opens session `name`; resolves
 * to the viewer's user id, read from the `auth_ok` the socket receives (the role hook's key).
 */
async function openAsViewer(page: Page, name: string): Promise<string> {
  let id: string | undefined;
  page.on("websocket", (socket) =>
    socket.on("framereceived", ({ payload }) => {
      if (typeof payload !== "string" || !payload.includes('"auth_ok"')) return;
      const message = JSON.parse(payload) as { type?: string; user?: { id?: string } };
      if (message.type === "auth_ok" && message.user?.id) id = message.user.id;
    }),
  );
  await signInAs(page, VIEWER, "viewer");
  await page.getByTestId("session-row").filter({ hasText: name }).click({ timeout: 60_000 });
  await expect(page.getByTestId("session-title")).toHaveText(name, { timeout: 30_000 });
  await expect.poll(() => id, { timeout: 30_000 }).toBeTruthy();
  return id!;
}

/** Every changing control of the session view (FR-004, session part); end and rename are in `session-menu`, interrupt has no control in the web client. */
const CHANGING = ["composer-input", "composer-menu", "model-chip", "effort-chip", "mode-chip", "session-menu"];

/** App-wide entry points that change things (FR-004, M3): New session, worktree, project and setup. */
const APP_WIDE = ["new-session-fab", "new-worktree-action", "project-actions", "add-project-action"];
/** The changes view's review controls (a viewer reads the diff and cannot send or mark it). */
const REVIEW = ["review-send"];

async function expectNoChangingControl(page: Page): Promise<void> {
  await expect(page.getByLabel("Prompt")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Send" })).toHaveCount(0);
  for (const id of CHANGING) await expect(page.getByTestId(id), id).toHaveCount(0);
}

// One test: each identity signs in once (an invite is one-shot), and the steps share its two pages.
test("US1, US3: the viewer reads live with no composer or action, the owner has them, and a role change shows them in place", async ({ page, browser }) => {
  test.setTimeout(300_000);
  const name = await startStructured(page);
  const structured = await openSessionId(page);
  const viewerContext = await browser.newContext();
  const viewer = await viewerContext.newPage();
  const id = await openAsViewer(viewer, name);
  const seen = viewer.getByTestId("transcript-view");
  await expect(seen).toBeVisible({ timeout: 30_000 });

  await test.step("US1-1, US1-2, US1-4, US3: the owner has the composer and actions, the viewer none", async () => {
    await expect(page.getByTestId("composer-input")).toBeVisible();
    // The mode and effort chips show once picked from the "+" menu (#2296), so the owner picks them first.
    await pickFromComposerMenu(page, "mode");
    await pickFromComposerMenu(page, "effort");
    for (const control of ["model-chip", "effort-chip", "mode-chip", "session-menu"]) await expect(page.getByTestId(control), control).toBeVisible();
    await expectNoChangingControl(viewer);
  });

  await test.step("US1-1: the transcript is live for the viewer", async () => {
    await page.getByLabel("Prompt").fill("hello from the owner");
    await page.getByRole("button", { name: "Send" }).click();
    await expect(seen).toContainText("Echo: hello from the owner", { timeout: 30_000 });
  });

  await test.step("US1-3: a permission prompt is information for the viewer, with no allow or deny", async () => {
    await page.getByLabel("Prompt").fill("run the tests, ask permission first");
    await page.getByRole("button", { name: "Send" }).click();
    const card = viewer.getByTestId("permission-card").last();
    await expect(card).toContainText("Bash asks for permission", { timeout: 30_000 });
    await expect(card).toContainText("npm test");
    await expect(card.getByRole("button", { name: "Allow", exact: true })).toHaveCount(0);
    await expect(card.getByRole("button", { name: "Deny", exact: true })).toHaveCount(0);
    await page.getByTestId("permission-card").last().getByRole("button", { name: "Allow", exact: true }).click();
    await expect(seen).toContainText("Echo: permission allow", { timeout: 30_000 });
    await expectNoChangingControl(viewer);
  });

  await test.step("FR-004: the viewer's terminal pane is a read-only notice, no terminal is opened", async () => {
    await startTerminal(page);
    const terminal = await openSessionId(page, structured);
    await openById(viewer, terminal, "read-only-notice");
    await expect(viewer.getByTestId("terminal-view")).toHaveCount(0);
    await openById(viewer, structured, "transcript-view");
  });

  await test.step("FR-004, SC-001 (app-wide): the viewer's sidebar and shell offer no new session, worktree, project or setup action; the owner's do", async () => {
    for (const control of ["new-worktree-action", "project-actions", "add-project-action", "new-session-fab"]) await expect(page.getByTestId(control).first(), control).toBeVisible();
    await expect(page.getByTestId("location-new-session")).not.toHaveCount(0);
    for (const control of [...APP_WIDE, "location-new-session", "location-setup"]) await expect(viewer.getByTestId(control), control).toHaveCount(0);
    await expect(viewer.getByTestId("sidebar-tree")).toBeVisible();
  });

  await test.step("FR-004: Alt+N opens New session for the owner and nothing for the viewer", async () => {
    await openById(page, structured, "transcript-view");
    await page.keyboard.press("Alt+KeyN");
    await expect(page.getByTestId("new-session-dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
    await viewer.keyboard.press("Alt+KeyN");
    await expect(viewer.getByTestId("new-session-dialog")).toHaveCount(0);
  });

  await test.step("FR-004: the changes view shows the diff area with no review controls for the viewer; the owner has them", async () => {
    await page.getByTestId("location-changes").first().click();
    await expect(page.getByTestId("changes-view")).toBeVisible({ timeout: 30_000 });
    for (const control of REVIEW) await expect(page.getByTestId(control).first(), control).toBeVisible();
    await viewer.getByTestId("location-changes").first().click();
    await expect(viewer.getByTestId("changes-view")).toBeVisible({ timeout: 30_000 });
    await expect(viewer.getByTestId("changes-refresh")).toBeVisible();
    for (const control of [...REVIEW, "review-mark", "review-drawer-toggle", "diff-comment-line"]) await expect(viewer.getByTestId(control), control).toHaveCount(0);
    await viewer.getByTestId("changes-close").click();
    await page.getByTestId("changes-close").click();
  });

  await test.step("FR-004: opening Settings directly shows the viewer the read-only notice; the owner sees the sections", async () => {
    await page.getByTestId("settings-open").click();
    await expect(page.getByTestId("settings-body-account")).toBeVisible({ timeout: 30_000 });
    await viewer.goto(`${WEB}/settings`);
    await expect(viewer.getByTestId("read-only-notice")).toBeVisible({ timeout: 30_000 });
    await expect(viewer.getByTestId("settings-page")).toBeVisible();
    for (const section of ["account", "daemons", "integrations", "tokens"]) await expect(viewer.getByTestId(`settings-body-${section}`), section).toHaveCount(0);
    await viewer.keyboard.press("Alt+KeyN");
    await expect(viewer.getByTestId("new-session-dialog")).toHaveCount(0);
    await openById(viewer, structured, "transcript-view");
  });

  await test.step("US1-5, SC-004: a role change shows and hides the composer within 5 s without a reload", async () => {
    let loads = 0;
    viewer.on("load", () => (loads += 1));
    await setRole(id, "operator");
    await expect(viewer.getByTestId("composer-input")).toBeVisible({ timeout: 5_000 });
    await expect(viewer.getByTestId("session-menu")).toBeVisible();
    await setRole(id, "viewer");
    await expect(viewer.getByTestId("composer-input")).toHaveCount(0, { timeout: 5_000 });
    expect(loads, "no reload").toBe(0);
  });
  await viewerContext.close();
});
