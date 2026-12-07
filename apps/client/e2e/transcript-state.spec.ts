// 2198 M4 (US4 scenarios 1-3, FR-010): the transcript shows subagent and prompt state truthfully.
// The mock's triggers (packages/protocol/src/mock/index.ts, `sendPrompt`, `createSession`): a prompt
// naming "CLI crash" ends with the CLI exiting while a subagent runs; one naming "background subagent"
// starts a background run that reports finished a moment after its turn ends; a new structured
// session's first prompt is delivered as the daemon delivers it.
import { expect, test, type Page } from "@playwright/test";
import { signIn, storePromptTemplate } from "./helpers";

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
