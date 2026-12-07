// The Setup dialog end to end against the real stack (#2061 T221, deferred from M6a2): save a project's
// setup command, run it in the project folder and read its output, see a failed run flagged in the
// dialog and tagged on the sidebar row (T217), and read the saved command back after a reload. The
// dialog's details run on the mock (tests/setup); the orchestrator and daemon restarts in Rust
// (ws_setup.rs). Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { type Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

let stack: Stack;
let repo: string;

test.beforeAll(async () => {
  stack = await startStack();
  repo = mkdtempSync(join(tmpdir(), "micold-e2e-setup-"));
  const git = (...args: string[]) => execFileSync("git", ["-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", ...args], { cwd: repo });
  git("init", "-q", "-b", "main");
  git("commit", "-q", "--allow-empty", "-m", "start");
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
  if (repo) rmSync(repo, { recursive: true, force: true });
});

async function signIn(page: Page): Promise<void> {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await page.getByRole("button", { name: /Local orchestrator/ }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible();
}

test("Setup: save a command, run it, see a failure flagged and tagged, read it back after a reload", async ({ page }) => {
  const name = basename(repo);
  await signIn(page);
  await expect(page.getByTestId("add-project-action")).toBeVisible({ timeout: 60_000 });
  await page.getByTestId("add-project-action").click();
  await page.getByTestId("add-project-dialog").getByRole("radio", { name: "Path on the daemon" }).click();
  await page.getByTestId("add-project-path").fill(repo);
  await page.getByTestId("add-project-dialog").getByRole("button", { name: "Add" }).click();
  await expect(page.getByTestId("project-header").filter({ hasText: name })).toBeVisible({ timeout: 70_000 });

  const dialog = page.getByTestId("project-setup-dialog");
  const save = async (command: string) => {
    const field = dialog.getByLabel("Setup command", { exact: true });
    const button = dialog.getByRole("button", { name: "Save setup command" });
    await field.fill(command);
    await button.click();
    // Saved once the field is editable again with Save off: while the save runs both are off, and
    // before it Save is on ("Saved." may already show from an earlier save).
    await expect(button).toBeDisabled({ timeout: 20_000 });
    await expect(field).toBeEnabled({ timeout: 20_000 });
    await expect(field).toHaveValue(command);
    await expect(dialog.getByText("Saved.", { exact: true })).toBeVisible();
  };
  const run = dialog.getByRole("button", { name: /^Run setup in / }).first();

  await page.getByRole("button", { name: `More actions for ${name}` }).click();
  await page.getByTestId("project-setup-action").click();
  await expect(dialog.getByText("No setup command.")).toBeVisible({ timeout: 20_000 });
  await save("echo hello-from-setup");
  await expect(run).toBeEnabled({ timeout: 20_000 });
  await run.click();
  await expect(dialog.getByText("Set up", { exact: true })).toBeVisible({ timeout: 30_000 });
  // Run shows the location's output.
  await expect(dialog.getByRole("button", { name: /^Hide the setup output of / }).first()).toBeVisible();
  await expect(dialog.getByText("hello-from-setup", { exact: true })).toBeVisible({ timeout: 20_000 });
  await expect(dialog.getByText("Exited with status 0.")).toBeVisible();

  await save("echo broken; exit 3");
  await expect(run).toBeEnabled({ timeout: 20_000 });
  await run.click();
  await expect(dialog.getByText("Setup failed", { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(dialog.getByRole("alert").filter({ hasText: /^Setup failed in / })).toBeVisible();
  await expect(dialog.getByText("Exited with status 3.")).toBeVisible({ timeout: 20_000 });
  await page.getByTestId("project-setup-close").click();
  await expect(page.getByTestId("location-setup").first()).toHaveText("Setup failed", { timeout: 20_000 });

  await page.reload();
  await signIn(page);
  await expect(page.getByTestId("location-setup").first()).toHaveText("Setup failed", { timeout: 30_000 });
  await page.getByRole("button", { name: `More actions for ${name}` }).click();
  await page.getByTestId("project-setup-action").click();
  await expect(dialog.getByLabel("Setup command", { exact: true })).toHaveValue("echo broken; exit 3", { timeout: 20_000 });
});
