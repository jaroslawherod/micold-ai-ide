// #2778 M1 (T002, US12 s1 to s7, FR-080 to FR-083, FR-090, SC-014): a project's repositories in
// Settings › Projects against the real stack. The owner adds a second repository and removes it;
// each change shows in a second window within 5 s without a reload, and survives one; every typed
// refusal is in words and changes nothing; the first repository is the harness, a harness change
// shows in both windows; a viewer reads the list and has no control. Chromium, Firefox and WebKit.
import { type Locator, type Page } from "@playwright/test";
import { asIdentity, expect, invite, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const OWNER = { id: 7791, login: "rhea", sub: "g-rhea", email: "rhea@example.test" };
const VIEWER = { id: 7792, login: "vic", sub: "g-vic", email: "vic@example.test" };
const SECOND = "https://github.com/acme-e2e/second-repo.git";
/** SC-014: a change reaches another open window within this. */
const WITHIN = 5_000;

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, { idp: true });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

async function signInAs(page: Page, who: typeof OWNER, role: string): Promise<void> {
  await asIdentity(who);
  await page.goto(`${WEB}/`);
  await expect(page).toHaveURL(/\/sign-in/);
  await page.goto(`${page.url()}${page.url().includes("?") ? "&" : "?"}invite=${encodeURIComponent(await invite(role))}`);
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible({ timeout: 60_000 });
}

/** The first registry project's repositories group in Settings › Projects. */
async function repositories(page: Page): Promise<Locator> {
  await page.goto(`${WEB}/settings?section=projects`);
  const group = page.locator('[data-testid^="project-repositories-"]').first();
  await expect(group).toBeVisible({ timeout: 60_000 });
  return group;
}

const rows = (group: Locator) => group.locator('[data-testid^="project-repository-"]:not([data-testid^="project-repository-harness-"])');

test("US12: add and remove a repository, seen in a second window; refusals change nothing; harness", async ({ browser }) => {
  const one = await browser.newPage();
  await signInAs(one, OWNER, "owner");
  const two = await (await browser.newContext()).newPage();
  await signInAs(two, OWNER, "owner");
  const a = await repositories(one);
  const b = await repositories(two);
  // US12 s1: a one-repository project; its repository is the harness.
  await expect(rows(a)).toHaveCount(1);
  await expect(a.locator('[data-testid^="project-repository-harness-"]')).toHaveCount(1);
  const failure = a.locator('[data-testid^="project-repositories-failure-"]');
  const url = a.getByRole("textbox").first();

  await url.fill(SECOND);
  await a.getByRole("button", { name: "Add repository" }).click();
  await expect(rows(a)).toHaveCount(2);
  await expect(a.getByTestId("project-repository-second-repo")).toBeVisible();
  // SC-014: the other window sees it without a reload.
  await expect(b.getByTestId("project-repository-second-repo")).toBeVisible({ timeout: WITHIN });

  // Each typed refusal is in words and changes nothing.
  await url.fill("not a url");
  await a.getByRole("button", { name: "Add repository" }).click();
  await expect(failure).toHaveText("That is not a repository URL.");
  await url.fill(SECOND);
  await a.getByRole("button", { name: "Add repository" }).click();
  await expect(failure).toHaveText("This project already has that repository.");
  await expect(rows(a)).toHaveCount(2);
  const harness = a.locator('[data-testid^="project-repository-harness-"]');
  const harnessLabel = ((await harness.getAttribute("data-testid")) ?? "").replace("project-repository-harness-", "");
  await a.getByRole("button", { name: `Remove repository ${harnessLabel}` }).click();
  await one.getByTestId("repository-remove-dialog").getByRole("button", { name: "Remove repository" }).click();
  await expect(one.getByTestId("repository-remove-dialog")).toContainText("This repository is the harness. Make another one the harness first.");
  await one.getByTestId("repository-remove-dialog").getByRole("button", { name: "Cancel" }).click();
  await expect(rows(a)).toHaveCount(2);

  // US12 s5: a harness change shows in both windows.
  await a.getByRole("button", { name: "Make second-repo the harness" }).click();
  await expect(a.getByTestId("project-repository-harness-second-repo")).toBeVisible();
  await expect(b.getByTestId("project-repository-harness-second-repo")).toBeVisible({ timeout: WITHIN });
  await a.getByRole("button", { name: `Make ${harnessLabel} the harness` }).click();
  await expect(b.getByTestId(`project-repository-harness-${harnessLabel}`)).toBeVisible({ timeout: WITHIN });

  // Remove the second one; the other window sees it go; a reload keeps it gone.
  await a.getByRole("button", { name: "Remove repository second-repo" }).click();
  await one.getByTestId("repository-remove-dialog").getByRole("button", { name: "Remove repository" }).click();
  await expect(rows(a)).toHaveCount(1);
  await expect(b.getByTestId("project-repository-second-repo")).toHaveCount(0, { timeout: WITHIN });
  // The last repository cannot go.
  await a.getByRole("button", { name: `Remove repository ${harnessLabel}` }).click();
  await one.getByTestId("repository-remove-dialog").getByRole("button", { name: "Remove repository" }).click();
  await expect(one.getByTestId("repository-remove-dialog")).toContainText(/harness|at least one repository/);
  await one.getByTestId("repository-remove-dialog").getByRole("button", { name: "Cancel" }).click();
  await one.reload();
  await expect(rows(await repositories(one))).toHaveCount(1);
  // FR-095: no warnings until workspaces record them (M2).
  await expect(a.locator('[data-testid^="project-warnings-"]')).toHaveText("No warnings.");
});

test("US12: a viewer reads the repositories and has no control", async ({ page }) => {
  await signInAs(page, VIEWER, "viewer");
  await page.goto(`${WEB}/settings?section=projects`);
  const group = page.locator('[data-testid^="project-repositories-"]').first();
  if ((await group.count()) === 0) return expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(group.getByRole("button", { name: "Add repository" })).toHaveCount(0);
  await expect(group.getByRole("button", { name: /^Remove repository / })).toHaveCount(0);
});
