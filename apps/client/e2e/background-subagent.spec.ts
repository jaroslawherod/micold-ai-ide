// #2232 US1 (FR-001, FR-002, SC-001): a background subagent stops showing as running when it is not.
// The mock's triggers (packages/protocol/src/mock/index.ts, `sendPrompt`): "refused background" answers
// a background call with an error result; "idle exit" launches a background run, ends the turn, then
// the CLI exits while idle; "long background subagent" launches one that never finishes.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

async function send(page: Page, row: number, text: string): Promise<void> {
  await page.getByTestId("session-row").nth(row).click();
  await page.getByLabel("Prompt", { exact: true }).fill(text);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByTestId("transcript-scroll")).toContainText(`Echo: ${text}`);
}

test("a background call refused with an error ends failed, never running", async ({ page }) => {
  await signIn(page);
  await send(page, 0, "refused background");
  const runs = page.getByTestId("spawn-run");
  await expect(runs).toHaveCount(1);
  await expect(runs.first()).toHaveText("general-purpose, failed: Deploy");
});

test("a CLI that exits while idle ends its running background subagent", async ({ page }) => {
  await signIn(page);
  await send(page, 0, "idle exit");
  const run = page.getByTestId("spawn-run").first();
  await expect(run).toHaveText("general-purpose, running: Watch the logs");
  await expect(run).toHaveText("general-purpose, ended: the CLI exited: Watch the logs", { timeout: 10_000 });
  await expect(page.getByTestId("spawn-run").filter({ hasText: "running" })).toHaveCount(0);
});

test("a successful background launch stays running", async ({ page }) => {
  await signIn(page);
  await send(page, 0, "long background subagent");
  await page.waitForTimeout(1500);
  await expect(page.getByTestId("spawn-run").first()).toHaveText("general-purpose, running: Watch the logs");
});

test("an idle exit in one session leaves another session's subagents running", async ({ page }) => {
  await signIn(page);
  await send(page, 0, "long background subagent");
  const first = page.getByTestId("session-row").first();
  const name = (await first.textContent())!;
  // A second structured session in the same project: the CLI exits there while idle.
  await page.getByRole("button", { name: "New session", exact: true }).first().click();
  await page.getByTestId("new-session-dialog").getByRole("button", { name: "Start" }).click();
  await page.getByLabel("Prompt", { exact: true }).fill("idle exit");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByTestId("spawn-run").first()).toHaveText(/ended: the CLI exited/, { timeout: 10_000 });
  await page.getByTestId("session-row").filter({ hasText: name }).first().click();
  await expect(page.getByTestId("spawn-run").first()).toHaveText("general-purpose, running: Watch the logs");
});

// #2296 FR-007 (T029): a subagent run is a group line with its type, entry count and state that folds
// open; a permission prompt from inside it shows while folded, attention-styled, with the same buttons.
test("a subagent shows as a group line, and its permission prompt shows while folded", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByLabel("Prompt", { exact: true }).fill("subagent permission");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const line = page.getByTestId("spawn-group-line");
  await expect(line).toHaveText("Explore subagent · 2 entries · running");
  await expect(page.getByTestId("transcript-scroll")).not.toContainText("Running the tests.");
  const card = page.getByTestId("permission-card");
  await expect(card).toBeVisible();
  await expect(card.getByTestId("permission-attention")).toHaveText("Needs your answer");
  for (const id of ["permission-allow", "permission-always", "permission-deny"]) await expect(card.getByTestId(id)).toBeVisible();
  // Attention style: a thicker start edge than an answered card's 1 px.
  const edges = await card.evaluate((n) => ({ left: parseFloat(getComputedStyle(n).borderLeftWidth), right: parseFloat(getComputedStyle(n).borderRightWidth) }));
  expect(edges.left).toBeGreaterThan(edges.right);
  await page.getByRole("button", { name: "Show the run (2 entries)" }).click();
  await expect(page.getByTestId("transcript-scroll")).toContainText("Running the tests.");
  await expect(card).toBeVisible();
  await card.getByTestId("permission-allow").click();
  await expect(card.getByTestId("permission-attention")).toHaveCount(0);
});
