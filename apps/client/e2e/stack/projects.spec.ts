// Projects and worktrees end to end against the real stack (#2061 T071, US2 independent test): add a
// git repository as a project, create a worktree on a new branch, start a session in it, and forget
// the project, whose files stay on disk. Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

let stack: Stack;
let repo: string;

test.beforeAll(async () => {
  stack = await startStack();
  // A repository with one commit: a worktree needs a HEAD to branch from.
  repo = mkdtempSync(join(tmpdir(), "micold-e2e-repo-"));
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

test("US2: add a repository, create a worktree, start a session in it, forget the project", async ({ page }) => {
  const name = basename(repo);
  const header = page.getByTestId("project-header").filter({ hasText: name });
  await signIn(page);
  await expect(page.getByRole("button", { name: "Add project" })).toBeVisible({ timeout: 60_000 });

  await page.getByRole("button", { name: "Add project" }).click();
  // #2081: the dialog opens on the URL field; this repository is a local path.
  await page.getByTestId("add-project-dialog").getByRole("radio", { name: "Path on the daemon" }).click();
  await page.getByTestId("add-project-path").fill(join(repo, "not-here"));
  await page.getByTestId("add-project-dialog").getByRole("button", { name: "Add" }).click();
  await expect(page.getByTestId("add-project-dialog").getByRole("alert")).toBeVisible({ timeout: 70_000 });
  await page.getByTestId("add-project-path").fill(repo);
  await page.getByTestId("add-project-dialog").getByRole("button", { name: "Add" }).click();
  await expect(header).toBeVisible({ timeout: 70_000 });

  // GitHub on the daemon (#2061 T079): this repository has no GitHub remote (and the runner may have no
  // `gh`), so the issue reads the review status needs are refused, and the project and the issue
  // picker say why in words, never "no PR".
  const githubRefusal = /This project has no GitHub remote\.|The daemon's machine has no GitHub CLI \(gh\) installed\./;
  await expect(page.getByTestId("review-failed").first()).toHaveText(githubRefusal, { timeout: 40_000 });
  await page.getByRole("button", { name: `New worktree in ${name}` }).click();
  await page.getByRole("radio", { name: "From a GitHub issue" }).click();
  await expect(page.getByTestId("new-worktree-dialog").getByRole("alert")).toHaveText(githubRefusal, { timeout: 40_000 });
  // Jira on the daemon (#2061 T084): this project has no Jira connection (and Jira may be off on the
  // daemon), so the ticket picker says why in words.
  await page.getByRole("radio", { name: "From a Jira ticket" }).click();
  await expect(page.getByTestId("new-worktree-dialog").getByRole("alert")).toHaveText(
    /This project has no Jira connection on its daemon\.|Jira is turned off in the daemon's settings\./,
    { timeout: 40_000 },
  );
  await page.getByRole("radio", { name: "New branch" }).click();
  await page.getByTestId("worktree-branch-name").fill("e2e-wt");
  await page.getByTestId("new-worktree-dialog").getByRole("button", { name: "Create" }).click();
  const session = page.getByTestId("new-session-dialog");
  await expect(session).toBeVisible({ timeout: 120_000 });
  await expect(session.getByRole("radio", { name: `${name} / e2e-wt` })).toBeVisible({ timeout: 30_000 });
  await expect(session.getByRole("radio", { name: `${name} / e2e-wt` })).toContainText("◉"); // the checked glyph (Choice)
  await session.getByRole("radio", { name: "Terminal" }).click();
  await session.getByRole("button", { name: "Start" }).click();
  await expect(page.getByTestId("terminal-view")).toBeVisible({ timeout: 10_000 });
  await page.getByTestId("terminal-screen").click();
  await page.keyboard.type("pwd");
  await page.keyboard.press("Enter");
  await expect(page.locator(".xterm-rows")).toContainText(".claude/worktrees/e2e-wt", { timeout: 10_000 });

  await page.getByRole("button", { name: `Forget project ${name}` }).click();
  await expect(page.getByTestId("forget-project-dialog")).toContainText("Its running sessions stop");
  await page.getByTestId("forget-project-dialog").getByRole("button", { name: "Forget" }).click();
  await expect(header).toHaveCount(0, { timeout: 30_000 });
  expect(existsSync(join(repo, ".git"))).toBe(true);
  expect(existsSync(join(repo, ".claude/worktrees/e2e-wt"))).toBe(true);
});
