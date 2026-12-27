// 2198 M4 (US4 scenarios 1-3, FR-010): the transcript shows subagent and prompt state truthfully.
// The mock's triggers (packages/protocol/src/mock/index.ts, `sendPrompt`, `createSession`): a prompt
// naming "CLI crash" ends with the CLI exiting while a subagent runs; one naming "background subagent"
// starts a background run that reports finished a moment after its turn ends; a new structured
// session's first prompt is delivered as the daemon delivers it.
import { expect, test, type Page } from "@playwright/test";
import { openSeeded, signIn, storePromptTemplate } from "./helpers";

async function send(page: Page, text: string): Promise<void> {
  await page.getByTestId("session-row").first().click();
  await page.getByLabel("Prompt", { exact: true }).fill(text);
  await page.getByRole("button", { name: "Send", exact: true }).click();
}

test("a CLI that exits mid-turn leaves no subagent shown running", async ({ page }) => {
  await signIn(page);
  await send(page, "CLI crash");
  await expect(page.getByTestId("transcript-cli-exited")).toBeVisible();
  const runs = page.getByTestId("spawn-run");
  await expect(runs).toHaveCount(1);
  await expect(runs.first()).toHaveText("general-purpose, ended: the CLI exited: Run the checks");
});

test("a background subagent stays running past its turn until it reports finished", async ({ page }) => {
  await signIn(page);
  await send(page, "background subagent");
  // The turn has ended: its outcome is in the transcript.
  await expect(page.getByTestId("transcript-scroll")).toContainText("Echo: background subagent");
  const run = page.getByTestId("spawn-run").first();
  await expect(run).toHaveText("general-purpose, running: Watch the build");
  await expect(run).toHaveText("general-purpose, finished: Watch the build", { timeout: 10_000 });
});

test("a first prompt identical to the template text shows exactly once", async ({ page }) => {
  await signIn(page);
  await storePromptTemplate(page, "Fix {issue_title}");
  await page.getByTestId("new-worktree-action").first().click();
  const dialog = page.getByTestId("new-worktree-dialog");
  await dialog.getByRole("radio", { name: "From a GitHub issue" }).click();
  await dialog.getByRole("radio", { name: /#42 Login crashes/ }).click();
  await page.getByRole("button", { name: "Create" }).click();
  const prompt = "Fix Login crashes on an empty password";
  await expect(page.getByTestId("new-session-first-prompt")).toHaveValue(prompt);
  // The user types the same text the template gave: still one prompt.
  await page.getByTestId("new-session-first-prompt").fill(prompt);
  await page.getByTestId("new-session-dialog").getByRole("button", { name: "Start" }).click();
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll).toContainText(prompt);
  await expect(page.getByTestId("transcript-entry").filter({ hasText: prompt })).toHaveCount(1);
  await expect(page.getByLabel("Prompt", { exact: true })).toHaveValue("");
});

// 2296 M1 (US1, US2, SC-001, FR-002, FR-003): the transcript is a conversation of tool cards.
test("ten tool calls show as ten collapsed cards, no caption lines, one avatar for the run", async ({ page }) => {
  await openSeeded(page, "seedToolRun");
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll).toContainText("Check 9");
  await expect(page.getByRole("button", { name: "Bash, Done" })).toHaveCount(10);
  await expect(page.getByRole("button", { name: "Show details" })).toHaveCount(0);
  await expect(scroll).not.toContainText("Tool call");
  await expect(scroll).not.toContainText("Assistant");
  // The mock session's own opening exchange comes first; the seeded run is the last assistant group.
  await expect(page.getByRole("group", { name: "You" }).last()).toContainText("Run the ten checks");
  const run = page.getByRole("group", { name: "Assistant" }).last();
  await expect(run.getByTestId("avatar-mark")).toHaveCount(1);
  await expect(run.getByRole("button", { name: "Bash, Done" })).toHaveCount(10);
  await expect(page.getByTestId("avatar-mark")).toHaveCount(await page.getByRole("group", { name: "Assistant" }).count());
});

test("a card opens to its input and result, and closes again", async ({ page }) => {
  await openSeeded(page, "seedToolRun");
  const card = page.getByRole("button", { name: "Bash, Done" }).first();
  await expect(card).toHaveAttribute("aria-expanded", "false");
  await expect(page.getByTestId("transcript-scroll")).not.toContainText("check 1 ok");
  await card.click();
  await expect(card).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByTestId("transcript-scroll")).toContainText('Bash {"command":"check 1"}');
  await expect(page.getByTestId("transcript-scroll")).toContainText("check 1 ok");
  await card.click();
  await expect(page.getByTestId("transcript-scroll")).not.toContainText("check 1 ok");
});

test("a card shows a visible focus ring when focused from the keyboard", async ({ page }) => {
  await openSeeded(page, "seedToolRun");
  const card = page.getByRole("button", { name: "Bash, Done" }).first();
  await card.focus();
  await page.keyboard.press("Enter");
  await expect(card).toHaveAttribute("aria-expanded", "true");
  const colour = () => card.evaluate((el) => getComputedStyle(el).borderTopColor);
  const focusedColour = await colour();
  await card.blur();
  expect(focusedColour).not.toBe(await colour());
  expect(focusedColour).not.toBe("rgba(0, 0, 0, 0)");
});

test("a call without a result, a result without a call, a failed and a truncated result all stay visible", async ({ page }) => {
  await openSeeded(page, "seedToolEdgeCases");
  const running = page.getByRole("button", { name: "Bash, Running" });
  await expect(running).toHaveCount(1);
  await expect(running).toHaveAttribute("aria-busy", "true");
  await expect(page.getByRole("button", { name: "Tool result, Done" })).toHaveCount(1);
  // The failed call is open, the others are folded (#2381 M5.3, US4 scenario 3).
  await expect(page.getByRole("button", { name: "Bash, Failed" })).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Bash, Failed" })).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByTestId("transcript-scroll")).toContainText("exit status 1");
  await expect(running).toHaveAttribute("aria-expanded", "false");
  await page.getByRole("button", { name: "Tool result, Done" }).click();
  await expect(page.getByTestId("transcript-scroll")).toContainText("orphan output");
  const cut = page.getByRole("button", { name: "Read, Done" });
  await cut.click();
  await expect(page.getByTestId("transcript-scroll")).toContainText("first lines of the log");
  await expect(page.getByTestId("transcript-scroll")).toContainText("Shortened: the full text is not shown.");
});

// 2296 M2 (US3, FR-004, FR-006): the run header stays in view with the status pill and figures.
test("the run header shows pill and figures, stays while scrolling, and holds the Raw events switch", async ({ page }) => {
  await signIn(page);
  await openSeeded(page, "seedToolRun");
  const header = page.getByTestId("transcript-header");
  await expect(header).toBeVisible();
  await expect(header.getByTestId("status-pill")).toContainText("Running");
  await expect(header.getByTestId("transcript-usage")).toContainText(/\d+ tool calls?/);
  await expect(header.getByTestId("transcript-usage")).toContainText(/\d+ subagents?/);
  const before = await header.boundingBox();
  await page.getByTestId("transcript-scroll").evaluate((el) => el.scrollTo(0, el.scrollHeight));
  expect(await header.boundingBox()).toEqual(before);
  await header.getByRole("switch", { name: "Raw events" }).click();
  await expect(header.getByRole("switch", { name: "Raw events" })).toBeChecked();
});

// BUG-2514: a session with history and no turn in progress, as one restored after a daemon restart,
// reads Idle. `session 3` is `d1-p1-l2-s1`, whose snapshot state is `idle` (mock fixture).
test("an idle session with a restored history reads Idle, not Running", async ({ page }) => {
  await signIn(page);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { seedToolRun(s: string): void } }).__micoldMock.seedToolRun("d1-p1-l2-s1"));
  await page.getByRole("treeitem", { name: "feature-2, branch feature/2" }).first().getByTestId("location-name").click();
  await page.keyboard.press("ArrowRight");
  await page.getByRole("treeitem", { name: "session 3, Idle" }).click();
  await expect(page.getByTestId("transcript-scroll")).toContainText("Check 9");
  await expect(page.getByTestId("transcript-header").getByTestId("status-pill")).toContainText("Idle");
});

test("the pill reads Needs your answer during a held permission prompt", async ({ page }) => {
  await signIn(page);
  await send(page, "permission please");
  await expect(page.getByTestId("status-pill")).toContainText("Needs your answer");
});

// #2381 M5.3: the banner shrinks the view, which must not push the newest lines out of it.
test("a reader at the bottom stays there when the connection banner appears", async ({ page }) => {
  await openSeeded(page, "seedLongTranscript");
  const scroll = page.getByTestId("transcript-scroll");
  const below = () => scroll.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight);
  await expect.poll(below).toBeLessThanOrEqual(1);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { dropConnection(): void } }).__micoldMock.dropConnection());
  await expect(page.getByTestId("transcript-banner")).toBeVisible();
  await expect.poll(below).toBeLessThanOrEqual(1);
});

// 2296 M2 follow-up: the Disconnected and Ended pills, which the mock reaches through its connection and end hooks.
test("the pill reads Disconnected while the connection is down and Ended once the transcript ends", async ({ page }) => {
  await openSeeded(page, "seedToolRun");
  const pill = page.getByTestId("transcript-header").getByTestId("status-pill");
  await expect(pill).toContainText("Running");
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { dropConnection(): void } }).__micoldMock.dropConnection());
  await expect(pill).toContainText("Disconnected");
  // The lost connection is a banner above the conversation, which stays readable (#2381 M5.3).
  const banner = page.getByTestId("transcript-banner");
  await expect(banner).toContainText("Connection lost.");
  expect((await banner.boundingBox())!.y).toBeLessThan((await page.getByTestId("transcript-scroll").boundingBox())!.y);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { restoreConnection(): void } }).__micoldMock.restoreConnection());
  await expect(pill).toContainText("Running");
  await expect(banner).toHaveCount(0);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { endTranscript(s: string): void } }).__micoldMock.endTranscript("d1-p1-l1-s1"));
  await expect(pill).toContainText("Ended");
});
