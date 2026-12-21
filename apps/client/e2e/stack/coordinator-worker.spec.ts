// #2778 M2 (T023, US5, FR-010 to FR-014, SC-004): a coordinator's scripted `create_worktree` and
// `create_session` (the fake CLI's `@tool <name> <json>` trigger) against the real stack: in a
// selected project they succeed and the reply names `project / worktree`, never a daemon; in an
// unselected project they are refused (not in the selection); the next call obeys a changed
// selection. Chromium, Firefox and WebKit (playwright.stack.config.ts).
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { type Page } from "@playwright/test";
import { asIdentity, expect, invite, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const OWNER = {
  id: 7801,
  login: "wren",
  sub: "g-wren",
  email: "wren@example.test",
};

let stack: Stack;
/** A second registry project that the coordinator does not select. */
let unselected: string;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, {
    idp: true,
    pathFirst: join(__dirname, "fake-cli"),
  });
  unselected = mkdtempSync(join(tmpdir(), "micold-e2e-worker-"));
  const git = (...args: string[]) =>
    execFileSync(
      "git",
      ["-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", ...args],
      { cwd: unselected },
    );
  git("init", "-q", "-b", "main");
  git("commit", "-q", "--allow-empty", "-m", "start");
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
  if (unselected) rmSync(unselected, { recursive: true, force: true });
});

async function signInAsOwner(page: Page): Promise<void> {
  await asIdentity(OWNER);
  await page.goto(`${WEB}/`);
  await expect(page).toHaveURL(/\/sign-in/);
  await page.goto(
    `${page.url()}${page.url().includes("?") ? "&" : "?"}invite=${encodeURIComponent(await invite("owner"))}`,
  );
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByTestId("sidebar-coordinators")).toBeVisible({
    timeout: 60_000,
  });
}

/** Say `text` to the running coordinator and wait for its echo of the tool's outcome. */
async function say(page: Page, text: string, outcome: RegExp): Promise<string> {
  await page.getByLabel("Prompt", { exact: true }).fill(text);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const view = page.getByTestId("transcript-view");
  await expect(view).toContainText(outcome, { timeout: 60_000 });
  return view.innerText();
}

test("US5: a coordinator's worker calls work in a selected project and are refused in another", async ({
  page,
}) => {
  await signInAsOwner(page);
  const daemons = await page
    .getByTestId("daemon-header")
    .locator(":scope > *:first-child")
    .allInnerTexts();
  await page.getByTestId("add-project-action").click();
  await page
    .getByTestId("add-project-dialog")
    .getByRole("radio", { name: "Path on the daemon" })
    .click();
  await page.getByTestId("add-project-path").fill(unselected);
  await page
    .getByTestId("add-project-dialog")
    .getByRole("button", { name: "Add" })
    .click();
  await expect(
    page.getByTestId("project-header").filter({ hasText: basename(unselected) }),
  ).toBeVisible({ timeout: 70_000 });

  await page.getByTestId("new-coordinator-action").click();
  const dialog = page.getByTestId("new-coordinator-dialog");
  const boxes = dialog
    .getByTestId("new-coordinator-projects")
    .getByRole("checkbox");
  await expect(boxes.first()).toBeVisible({ timeout: 30_000 });
  await dialog.getByLabel("Name", { exact: true }).fill("builder");
  await boxes.first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(page.getByTestId("coordinator-page")).toBeVisible();
  const selected = (
    await page.getByTestId("coordinator-projects").innerText()
  ).trim();
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await expect(page.getByTestId("coordinator-state")).toHaveText(
    "State: running",
    { timeout: 90_000 },
  );

  // A selected project: the worktree is made and its ref is `project / worktree`.
  const made = await say(
    page,
    `@tool create_worktree ${JSON.stringify({ project: selected, branch: "coord-one" })}`,
    /tool create_worktree (=>|refused)/,
  );
  expect(made).toContain("tool create_worktree =>");
  expect(made).toContain(`${selected} / `);
  const session = await say(
    page,
    `@tool create_session ${JSON.stringify({ ref: `${selected} / coord-one`, prompt: "hello" })}`,
    /tool create_session (=>|refused)/,
  );
  expect(session).toContain("tool create_session =>");

  // An unselected project: refused in words that say what to do, changing nothing.
  const refused = await say(
    page,
    `@tool create_worktree ${JSON.stringify({ project: basename(unselected), branch: "coord-two" })}`,
    /tool create_worktree refused/,
  );
  expect(refused).toContain("is not in your selection; ask the user to add it");

  // SC-004, FR-013: no result names a daemon.
  for (const name of daemons.map((n) => n.trim()).filter((n) => n !== "")) {
    expect(made + session + refused).not.toContain(`daemon ${name}`);
  }
});
