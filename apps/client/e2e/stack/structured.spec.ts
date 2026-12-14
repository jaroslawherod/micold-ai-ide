// A structured agent session end to end against the real stack (#2061 T054, US3 scenario 1): start a
// Claude Code session as a structured transcript, send a prompt, and see the reply arrive in the
// transcript without a reload. The daemon runs a stand-in `claude` (fake-cli/claude) that speaks
// stream-json from the recorded fixtures. Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { expect, test, chooseLocalSignIn } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";
import { pickFromComposerMenu } from "../helpers";

let stack: Stack;

test.beforeAll(async () => {
  stack = await startStack(undefined, { pathFirst: join(__dirname, "fake-cli") });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

async function signIn(page: Page): Promise<void> {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await chooseLocalSignIn(page);
  await expect(page.getByTestId("sidebar")).toBeVisible();
}

/** Starts a structured Claude Code session from the dialog; returns its name as the header shows it. */
async function startStructured(page: Page): Promise<string> {
  await expect(page.getByTestId("new-session-fab")).toBeVisible({ timeout: 60_000 });
  await page.getByTestId("new-session-fab").click();
  const dialog = page.getByTestId("new-session-dialog");
  await dialog.getByTestId("new-session-next").click();
  await expect(dialog.getByRole("radio", { name: "claude_code" })).toBeVisible({ timeout: 60_000 });
  await dialog.getByRole("radio", { name: "claude_code" }).click();
  // No checkbox: a Claude session is structured by default (#2225 FR-006).
  await expect(dialog.getByRole("checkbox")).toHaveCount(0);
  await dialog.getByRole("button", { name: "Start" }).click();
  await expect(page.getByTestId("transcript-view")).toBeVisible({ timeout: 30_000 });
  return (await page.getByTestId("session-title").textContent()) ?? "";
}

test("US3-1: a prompt's reply streams into the transcript without a reload", async ({ page }) => {
  await signIn(page);
  const name = await startStructured(page);
  const navigations: string[] = [];
  page.on("framenavigated", (f) => f === page.mainFrame() && navigations.push(f.url()));
  const box = page.getByLabel("Prompt");
  await box.click();
  await box.fill("hello from the web");
  await page.keyboard.press(process.platform === "darwin" ? "Meta+Enter" : "Control+Enter");
  const transcript = page.getByTestId("transcript-view");
  await expect(transcript).toContainText("hello from the web", { timeout: 30_000 });
  await expect(transcript).toContainText("Echo: hello from the web", { timeout: 30_000 });
  await expect(box).toHaveValue("");
  expect(navigations).toEqual([]);
  // A second prompt through the Send button follows the first, in order.
  await box.fill("second");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(transcript).toContainText("Echo: second", { timeout: 30_000 });
  const text = (await transcript.textContent()) ?? "";
  expect(text.indexOf("Echo: hello from the web")).toBeLessThan(text.indexOf("Echo: second"));
  // A reload shows the same transcript again (its history), not an empty one.
  await page.reload();
  await signIn(page);
  await page.getByTestId("session-row").filter({ hasText: name }).click({ timeout: 60_000 });
  await expect(page.getByTestId("transcript-view")).toContainText("Echo: second", { timeout: 30_000 });
});

test("US3-2: a permission prompt under its tool call is approved and the agent continues", async ({ page }) => {
  await signIn(page);
  await startStructured(page);
  const transcript = page.getByTestId("transcript-view");
  const box = page.getByLabel("Prompt");
  await box.fill("run the tests, ask permission first");
  await page.getByRole("button", { name: "Send" }).click();
  const card = page.getByTestId("permission-card");
  await expect(card).toBeVisible({ timeout: 30_000 });
  await expect(card).toContainText("Bash asks for permission");
  await expect(card).toContainText("npm test");
  await card.getByRole("button", { name: "Allow", exact: true }).click();
  await expect(card.getByTestId("permission-resolution")).toHaveText("Allowed.", { timeout: 30_000 });
  await expect(transcript).toContainText("Echo: permission allow", { timeout: 30_000 });
  await expect(card.getByRole("button", { name: "Allow", exact: true })).toHaveCount(0);
});

test("US3 (#2061 T268, FR-040): a subagent's run is in the spawn tree, its entries folded under its call", async ({ page }) => {
  await signIn(page);
  await startStructured(page);
  const transcript = page.getByTestId("transcript-view");
  await page.getByLabel("Prompt").fill("find the tests with a subagent");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(transcript).toContainText("Echo: find the tests with a subagent", { timeout: 30_000 });
  await expect(page.getByTestId("spawn-run")).toHaveText("Explore, finished: Find the tests");
  await expect(transcript).not.toContainText("Looking for the tests.");
  await transcript.getByRole("button", { name: "Show the run (1 entry)" }).click();
  await expect(transcript).toContainText("Looking for the tests.");
});

test("FR-030: the effort is switched and the session keeps it", async ({ page }) => {
  await signIn(page);
  await startStructured(page);
  // The effort chip beside Send opens the levels (2174 FR-028).
  await pickFromComposerMenu(page, "effort");
  const chip = page.getByTestId("effort-chip");
  await chip.click();
  await page.getByRole("menuitem", { name: "High", exact: true }).click();
  // The label follows the session row the feed upserts, so the daemon kept the choice.
  await expect(chip).toHaveText("Effort: High", { timeout: 30_000 });
});

test("FR-003: the model is switched and the session keeps it", async ({ page }) => {
  await signIn(page);
  await startStructured(page);
  // The model chip shows under the bar without the "+" menu (#2344 FR-001).
  const chip = page.getByTestId("model-chip");
  await expect(chip).toHaveText("Model: Default");
  await chip.click();
  await page.getByRole("menuitem", { name: "Opus", exact: true }).click();
  // The label follows the session row the feed upserts, so the daemon kept the choice (US1-3).
  await expect(chip).toHaveText("Model: Opus", { timeout: 30_000 });
  // A reload reads the row again from the daemon (SC-003).
  await page.reload();
  await expect(page.getByTestId("transcript-view")).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId("model-chip")).toHaveText("Model: Opus", { timeout: 30_000 });
});

test("US3-3: a session that asks for the user while elsewhere is listed in the attention list", async ({ page }) => {
  await signIn(page);
  await startStructured(page);
  const rows = page.getByTestId("attention-row");
  const before = await rows.count();
  // Waiting sessions left by earlier tests are in the list without the flag: count the flags apart.
  const flags = page.getByTestId("session-attention");
  const flagged = await flags.count();
  // The user is elsewhere: this window has no focus, so it reports nothing in view (M5g1). Without
  // that the daemon counts the session as read while the withdrawal from leaving it is in flight,
  // and the agent's request (instant here) raises no attention.
  await page.evaluate(() => {
    document.hasFocus = () => false;
    window.dispatchEvent(new Event("blur"));
  });
  // The prompt makes the agent stop on a permission request; the user goes to the Overview meanwhile.
  await page.getByLabel("Prompt").fill("run the tests, ask permission first");
  await page.getByRole("button", { name: "Send" }).click();
  await page.getByRole("button", { name: "Overview" }).first().click();
  await expect(page.getByTestId("transcript-view")).toHaveCount(0);
  await expect(page.getByTestId("attention-list")).toBeVisible({ timeout: 30_000 });
  await expect(rows).toHaveCount(before + 1, { timeout: 30_000 });
  await expect(flags).toHaveCount(flagged + 1);
  // Opening it from the list shows the question that waits for the user.
  await rows.last().click();
  await expect(page.getByTestId("permission-card").last()).toBeVisible({ timeout: 30_000 });
});

test("#2206 US1: a new structured session runs in Auto, keeps it after the CLI's init, and switches", async ({ page }) => {
  await signIn(page);
  await startStructured(page);
  // The dialog sends Auto untouched; the chip shows the mode the daemon stored for the launch.
  await pickFromComposerMenu(page, "mode");
  const chip = page.getByTestId("mode-chip");
  await expect(chip).toHaveText("Mode: Auto", { timeout: 30_000 });
  // The CLI's `init` reports the launched mode: a build that launched without `--permission-mode auto`
  // would report Default here, and the session would fall back with the notice.
  await page.getByLabel("Prompt").fill("hello in auto");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByTestId("transcript-view")).toContainText("Echo: hello in auto", { timeout: 30_000 });
  await expect(chip).toHaveText("Mode: Auto");
  await expect(page.getByTestId("mode-auto-unavailable")).toHaveCount(0);
  await chip.click();
  await page.getByRole("menuitem", { name: "Plan", exact: true }).click();
  await expect(chip).toHaveText("Mode: Plan", { timeout: 30_000 });
});

/** The agent calls MCP `stop_session` on its own session; returns the confirmation dialog the web client shows. */
async function askToStopItself(page: Page) {
  await page.getByLabel("Prompt").fill("please stop yourself");
  await page.getByRole("button", { name: "Send" }).click();
  const dialog = page.getByTestId("confirmation-dialog");
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  await expect(dialog).toContainText("stop the session");
  // The dialog quotes the daemon's session name, which can differ from the header's fallback label.
  await expect(dialog).toContainText(/stop the session “[^”]+”/);
  await expect(dialog).toContainText("stop_session");
  await expect(dialog).toContainText("This ends the session that asked.");
  return dialog;
}

test("#2354: an agent's stop_session is confirmed in the web client and the session stops", async ({ page }) => {
  await signIn(page);
  const name = await startStructured(page);
  const dialog = await askToStopItself(page);
  // `name` is the default title, which every session on the shared stack carries, so it names many
  // rows and a locator on it alone breaks strict mode (#2427). Count the rows with that title in the
  // Working and Stopped states before the stop: this session's row moves from the one to the other.
  const titled = page.getByTestId("session-row").filter({ hasText: name });
  const inState = (state: string) => titled.filter({ has: page.getByTestId("state-text").filter({ hasText: new RegExp(`^${state}$`) }) });
  await expect.poll(() => inState("Working").count(), { timeout: 30_000 }).toBeGreaterThan(0);
  const workingBefore = await inState("Working").count();
  const stoppedBefore = await inState("Stopped").count();
  await dialog.getByRole("button", { name: "Confirm" }).click();
  await expect(dialog).toHaveCount(0);
  // The daemon replies "scheduled" and ends the session: its row leaves the working state, which the
  // open turn (the agent waited on the tool call) held until the stop.
  await expect.poll(() => inState("Working").count(), { timeout: 30_000 }).toBeLessThan(workingBefore);
  await expect.poll(() => inState("Stopped").count(), { timeout: 30_000 }).toBe(stoppedBefore + 1);
});

test("#2354: denying an agent's stop_session returns a refusal to the agent and the session keeps running", async ({ page }) => {
  await signIn(page);
  await startStructured(page);
  const dialog = await askToStopItself(page);
  await dialog.getByRole("button", { name: "Deny" }).click();
  await expect(dialog).toHaveCount(0);
  const transcript = page.getByTestId("transcript-view");
  await expect(transcript).toContainText("stop_session refused", { timeout: 30_000 });
  await expect(transcript).toContainText("declined by the user");
  // Still running: a next prompt is answered by the same session.
  await page.getByLabel("Prompt").fill("still there?");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(transcript).toContainText("Echo: still there?", { timeout: 30_000 });
});
