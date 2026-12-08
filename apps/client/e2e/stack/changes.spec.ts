// The Changes view wired to the real stack (#2098 T031, US1 and US2): add a repository whose project root
// has uncommitted, untracked, renamed, deleted and binary changes, open Changes from its row, read the
// header, the rows and the diffs, then Refresh and the daemon offline. A thin wiring smoke: the keyboard,
// Polish and narrow-viewport behaviour run on the mock (e2e/changes.spec.ts, #2121). Chromium, Firefox
// and WebKit (playwright.stack.config.ts).
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { type Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

let stack: Stack;
let repo: string;
let added = false; // the stack is shared by the tests: the project is added once

test.beforeAll(async () => {
  stack = await startStack(undefined, { daemonOptional: true });
  repo = mkdtempSync(join(tmpdir(), "micold-e2e-changes-"));
  const git = (...args: string[]) => execFileSync("git", ["-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", ...args], { cwd: repo });
  git("init", "-q", "-b", "main");
  mkdirSync(join(repo, "src"));
  writeFileSync(join(repo, "src/app.ts"), "import { run } from './run';\nrun(1);\n\n");
  writeFileSync(join(repo, "src/gone.ts"), "export const gone = 1;\n");
  writeFileSync(join(repo, "src/old.ts"), "export const kept = 1;\nexport const more = 2;\nexport const rest = 3;\n");
  writeFileSync(join(repo, "logo.bin"), Buffer.from([0, 1, 2, 0, 255, 0]));
  git("add", "-A");
  git("commit", "-q", "-m", "start");
  // Uncommitted: an edit, a deletion, a rename (staged), a changed binary, and an untracked file.
  writeFileSync(join(repo, "src/app.ts"), "import { run } from './run';\nrun(2);\n\n");
  rmSync(join(repo, "src/gone.ts"));
  git("mv", "src/old.ts", "src/renamed.ts");
  writeFileSync(join(repo, "logo.bin"), Buffer.from([0, 9, 9, 0, 255, 0]));
  writeFileSync(join(repo, "notes.txt"), "one\ntwo\nthree\n");
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
  if (repo) rmSync(repo, { recursive: true, force: true });
});

// Adds the repository once (the first test); the later ones find the project already listed.
async function openChanges(page: Page): Promise<number> {
  const name = basename(repo);
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await page.getByRole("button", { name: /Local orchestrator/ }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible();
  if (!added) await addProject(page);
  added = true;
  await expect(page.getByTestId("project-header").filter({ hasText: name })).toBeVisible({ timeout: 70_000 });
  // The demo project is listed too (MICOLD_LOCAL_DEMO=1): open Changes on the added project's root, not the first row on the page.
  // The tree's rows are flat siblings: the project row's next row is its `default` worktree (2174 FR-022).
  const project = page.getByTestId("project-section").filter({ has: page.getByTestId("project-header").filter({ hasText: name }) });
  await project.locator("xpath=following-sibling::*[1]").getByTestId("location-changes").click();
  return Date.now();
}

async function addProject(page: Page): Promise<void> {
  await page.getByTestId("add-project-action").click();
  await page.getByTestId("add-project-dialog").getByRole("radio", { name: "Path on the daemon" }).click();
  await page.getByTestId("add-project-path").fill(repo);
  await page.getByTestId("add-project-dialog").getByRole("button", { name: "Add" }).click();
}

// Waits for the five rows; when they never come, attaches the Changes view's text (loading, failed or empty) so the run shows why.
async function expectFiveRows(page: Page): Promise<void> {
  try {
    await expect(page.getByTestId("changed-file")).toHaveCount(5, { timeout: 60_000 });
  } catch (error) {
    const view = (await page.getByTestId("changes-view").innerText({ timeout: 2_000 }).catch((e: unknown) => `no changes-view: ${String(e)}`));
    await test.info().attach("changes-view", { body: view, contentType: "text/plain" });
    console.log(`changes-view text:\n${view}`);
    throw error;
  }
}

test("US1, US2: the project root's changes, header, rows and diffs", async ({ page }) => {
  const started = await openChanges(page);
  await expectFiveRows(page);
  expect(Date.now() - started).toBeLessThanOrEqual(3_000); // SC-001, measured from the click, project ready
  // The root is compared with HEAD: no base branch, no ahead or behind.
  await expect(page.getByTestId("changes-base")).toHaveText("uncommitted changes against HEAD");
  await expect(page.getByTestId("changes-ahead-behind")).toHaveCount(0);
  await expect(page.getByTestId("changed-file").filter({ hasText: "notes.txt" })).toContainText("untracked");
  await expect(page.getByTestId("changed-file").filter({ hasText: "src/old.ts → src/renamed.ts" })).toBeVisible();
  await expect(page.getByTestId("changed-file").filter({ hasText: "logo.bin" })).toContainText("binary");

  const picked = Date.now();
  await page.getByTestId("changed-file").filter({ hasText: "src/app.ts" }).click();
  await expect(page.getByTestId("diff-line-removed")).toContainText("run(1);", { timeout: 10_000 });
  expect(Date.now() - picked).toBeLessThanOrEqual(2_000); // SC-002
  await expect(page.getByTestId("diff-line-added")).toContainText("run(2);");
  await page.getByTestId("changed-file").filter({ hasText: "notes.txt" }).click();
  await expect(page.getByTestId("diff-line-added")).toHaveCount(3);
  await page.getByTestId("changed-file").filter({ hasText: "logo.bin" }).click();
  await expect(page.getByTestId("diff-note")).toHaveText("Binary file: no content is shown.");
});

// US3 (T036): an edit shows after Refresh; with the daemon stopped, Refresh keeps the last list marked
// stale. Runs last: it stops the stack's daemon.
test("US3: Refresh, then the daemon offline and the list stale", async ({ page }) => {
  await openChanges(page);
  await expectFiveRows(page);
  await page.getByTestId("changed-file").filter({ hasText: "src/app.ts" }).click();
  await expect(page.getByTestId("diff-line-added")).toContainText("run(2);", { timeout: 10_000 });
  writeFileSync(join(repo, "src/app.ts"), "import { run } from './run';\nrun(3);\nrun(4);\n\n");
  await page.getByTestId("changes-refresh").click();
  await expect(page.getByTestId("diff-line-added")).toContainText(["run(3);", "run(4);"], { timeout: 10_000 });
  await expect(page.getByTestId("changed-file").filter({ hasText: "src/app.ts" })).toContainText("+2 -1");

  process.kill(Number(readFileSync(join(stack.dir, "daemon.pid"), "utf8").trim()), "SIGTERM");
  await expect(async () => {
    await page.getByTestId("changes-refresh").click();
    await expect(page.getByTestId("changes-stale")).toHaveText("The daemon is offline. This is the last list read and may be out of date.", { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
  await expect(page.getByTestId("changed-file")).toHaveCount(5);
});
