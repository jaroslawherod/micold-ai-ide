// A viewer reads but changes nothing, end to end on the real stack (#1736, US2, Constitution I): the
// owner signs in by the local link and starts a structured session (the stand-in `claude` of
// fake-cli); a second browser context signs in through the fake provider as an invited viewer and
// opens it. Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { asIdentity, expect, invite, test } from "./fixtures";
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

/** Signs `page` in through the fake provider as an invited viewer and opens session `name`. */
async function openAsViewer(page: Page, name: string): Promise<void> {
  await signInAs(page, VIEWER, "viewer");
  await page.getByTestId("session-row").filter({ hasText: name }).click({ timeout: 60_000 });
  await expect(page.getByTestId("transcript-view")).toBeVisible({ timeout: 30_000 });
}

test("US2-1: a viewer's prompt is refused on the existing error surface and never reaches the session", async ({ page, browser }) => {
  const name = await startStructured(page);
  const viewerContext = await browser.newContext();
  const viewer = await viewerContext.newPage();
  await openAsViewer(viewer, name);
  // The composer is still mounted for a viewer until M2 hides it: the server is the guard.
  await viewer.getByLabel("Prompt").fill("from the viewer");
  await viewer.getByRole("button", { name: "Send" }).click();
  await expect(viewer.getByRole("alert")).toContainText("Only the orchestrator's owner may change this.", { timeout: 30_000 });
  // The owner's transcript shows no new user turn, and the agent never answered one.
  const transcript = page.getByTestId("transcript-view");
  await expect(transcript).not.toContainText("from the viewer");
  await expect(transcript).not.toContainText("Echo: from the viewer");
  await viewerContext.close();
});
