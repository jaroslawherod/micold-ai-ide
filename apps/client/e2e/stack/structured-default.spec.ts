// #2225 (FR-001, FR-002 (1)-(3), FR-006, SC-001): a Claude Code session started from the web against
// the real stack is structured without anyone asking for it. The dialog has no Structured checkbox,
// the create request carries no `structured` field, and the daemon still starts a structured
// transcript. Before #2225 a create without `structured` started a terminal session: these tests
// fail on that daemon because no transcript appears. The worktree-from-issue entry point opens the
// same dialog with a first prompt (tests/projects/promptPrefill.test.tsx). Chromium, Firefox and
// WebKit, in English and Polish (the feature adds no string).
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { expect, test, chooseLocalSignIn } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

let stack: Stack;

test.beforeAll(async () => {
  stack = await startStack(undefined, { pathFirst: join(__dirname, "fake-cli") });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

/** Every `create_session` request the page sends over its client-API socket. */
function createRequests(page: Page): Record<string, unknown>[] {
  const sent: Record<string, unknown>[] = [];
  page.on("websocket", (ws) =>
    ws.on("framesent", ({ payload }) => {
      if (typeof payload !== "string") return;
      try {
        const message = JSON.parse(payload) as Record<string, unknown>;
        if (message.type === "create_session") sent.push(message);
      } catch {
        // Not JSON: not a request.
      }
    }),
  );
  return sent;
}

async function signIn(page: Page): Promise<void> {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await chooseLocalSignIn(page);
  await expect(page.getByTestId("sidebar")).toBeVisible();
  await expect(page.getByTestId("new-session-fab")).toBeVisible({ timeout: 60_000 });
}

/** Picks Claude Code in the open dialog, checks it has no checkbox, and starts it. */
async function startClaude(page: Page, start: string): Promise<void> {
  const dialog = page.getByTestId("new-session-dialog");
  await dialog.getByTestId("new-session-next").click();
  await expect(dialog.getByRole("radio", { name: "claude_code" })).toBeVisible({ timeout: 60_000 });
  await dialog.getByRole("radio", { name: "claude_code" }).click();
  await expect(dialog.getByRole("checkbox")).toHaveCount(0);
  await dialog.getByRole("button", { name: start }).click();
}

async function expectStructured(page: Page, sent: Record<string, unknown>[]): Promise<void> {
  await expect(page.getByTestId("transcript-view")).toBeVisible({ timeout: 30_000 });
  expect(sent).toHaveLength(1);
  expect(sent[0]).not.toHaveProperty("structured");
  expect(sent[0]!.kind).toEqual({ provider: "claude_code" });
}

test("the New session button starts a structured Claude session without asking (FR-002 (1)-(2))", async ({ page }) => {
  const sent = createRequests(page);
  await signIn(page);
  await page.getByTestId("new-session-fab").click();
  await startClaude(page, "Start");
  await expectStructured(page, sent);
});

test("the new-session shortcut starts a structured Claude session without asking (FR-002 (3))", async ({ page }) => {
  const sent = createRequests(page);
  await signIn(page);
  await page.getByTestId("sidebar").click();
  await page.keyboard.press("Alt+KeyN");
  await startClaude(page, "Start");
  await expectStructured(page, sent);
});

test("in Polish the dialog has no checkbox either and the session is structured (FR-006)", async ({ page }) => {
  await page.addInitScript(() => window.localStorage.setItem("micold.locale", "pl"));
  const sent = createRequests(page);
  await signIn(page);
  await page.getByTestId("new-session-fab").click();
  await startClaude(page, "Uruchom");
  await expectStructured(page, sent);
});
