// #2778 M1 (T002, US12 s1 to s7, FR-080 to FR-083, FR-090, SC-014): a project's repositories in
// Settings › Projects against the real stack. The owner adds a second repository and removes it;
// each change shows in a second window within 5 s without a reload, and survives one; every typed
// refusal is in words and changes nothing; the first repository is the harness, a harness change
// shows in both windows; a viewer reads the list and has no control. Chromium, Firefox and WebKit.
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { type Locator, type Page } from "@playwright/test";
import { asIdentity, expect, invite, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const OWNER = {
  id: 7791,
  login: "rhea",
  sub: "g-rhea",
  email: "rhea@example.test",
};
const VIEWER = {
  id: 7792,
  login: "vic",
  sub: "g-vic",
  email: "vic@example.test",
};
const SECOND = "https://github.com/acme-e2e/second-repo.git";
/** SC-014: a change reaches another open window within this. */
const WITHIN = 5_000;

let stack: Stack;
/** A second project's repository (a local one, no clone): repository_in_use needs another project. */
let other: string;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, { idp: true });
  other = mkdtempSync(join(tmpdir(), "micold-e2e-other-"));
  const git = (...args: string[]) =>
    execFileSync(
      "git",
      ["-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", ...args],
      { cwd: other },
    );
  git("init", "-q", "-b", "main");
  git("commit", "-q", "--allow-empty", "-m", "start");
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
  if (other) rmSync(other, { recursive: true, force: true });
});

async function signInAs(
  page: Page,
  who: typeof OWNER,
  role: string,
): Promise<void> {
  await asIdentity(who);
  await page.goto(`${WEB}/`);
  await expect(page).toHaveURL(/\/sign-in/);
  await page.goto(
    `${page.url()}${page.url().includes("?") ? "&" : "?"}invite=${encodeURIComponent(await invite(role))}`,
  );
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible({ timeout: 60_000 });
}

const GROUP =
  '[data-testid^="project-repositories-"]:not([data-testid^="project-repositories-failure-"])';

/** The repositories group of the local project at `path` (identity `local:<daemon>:<path>`), else the stack's
 *  seeded one: the only project the registry holds before this file adds one at `other` (asserted in the first test). */
async function repositories(page: Page, path?: string): Promise<Locator> {
  await page.goto(`${WEB}/settings?section=projects`);
  const group = path
    ? page.locator(
        `[data-testid^="project-repositories-local:"][data-testid$=":${path}"]`,
      )
    : // Not the project this file adds at `other`, which the registry may list first.
      page.locator(`${GROUP}:not([data-testid$=":${other}"])`).first();
  await expect(group).toBeVisible({ timeout: 60_000 });
  return group;
}

const rows = (group: Locator) =>
  group.locator(
    '[data-testid^="project-repository-"]:not([data-testid^="project-repository-harness-"])',
  );

test("US12: add and remove a repository, seen in a second window; refusals change nothing; harness", async ({
  browser,
}) => {
  const one = await browser.newPage();
  await signInAs(one, OWNER, "owner");
  const two = await (await browser.newContext()).newPage();
  await signInAs(two, OWNER, "owner");
  const a = await repositories(one);
  // The stack seeds exactly one registry project, so `a` is it, with exactly one repository.
  await expect(one.locator(GROUP)).toHaveCount(1);
  const b = await repositories(two);
  // US12 s1: a one-repository project; its repository is the harness.
  await expect(rows(a)).toHaveCount(1);
  await expect(
    a.locator('[data-testid^="project-repository-harness-"]'),
  ).toHaveCount(1);
  const failure = a.locator('[data-testid^="project-repositories-failure-"]');
  const url = a.getByRole("textbox").first();

  await url.fill(SECOND);
  await a.getByRole("button", { name: "Add repository" }).click();
  await expect(rows(a)).toHaveCount(2);
  await expect(a.getByTestId("project-repository-second-repo")).toBeVisible();
  // SC-014: the other window sees it without a reload.
  await expect(b.getByTestId("project-repository-second-repo")).toBeVisible({
    timeout: WITHIN,
  });

  // Each typed refusal is in words and changes nothing.
  await url.fill("not a url");
  await a.getByRole("button", { name: "Add repository" }).click();
  await expect(failure).toHaveText("That is not a repository URL.");
  await url.fill(SECOND);
  await a.getByRole("button", { name: "Add repository" }).click();
  await expect(failure).toHaveText("This project already has that repository.");
  await expect(rows(a)).toHaveCount(2);
  const harness = a.locator('[data-testid^="project-repository-harness-"]');
  const harnessLabel = (
    (await harness.getAttribute("data-testid")) ?? ""
  ).replace("project-repository-harness-", "");
  await a
    .getByRole("button", { name: `Remove repository ${harnessLabel}` })
    .click();
  await one
    .getByTestId("repository-remove-dialog")
    .getByRole("button", { name: "Remove repository" })
    .click();
  await expect(one.getByTestId("repository-remove-dialog")).toContainText(
    "This repository is the harness. Make another one the harness first.",
  );
  await one
    .getByTestId("repository-remove-dialog")
    .getByRole("button", { name: "Cancel" })
    .click();
  await expect(rows(a)).toHaveCount(2);

  // US12 s5: a harness change shows in both windows.
  await a.getByRole("button", { name: "Make second-repo the harness" }).click();
  await expect(
    a.getByTestId("project-repository-harness-second-repo"),
  ).toBeVisible();
  await expect(
    b.getByTestId("project-repository-harness-second-repo"),
  ).toBeVisible({ timeout: WITHIN });
  await a
    .getByRole("button", { name: `Make ${harnessLabel} the harness` })
    .click();
  await expect(
    b.getByTestId(`project-repository-harness-${harnessLabel}`),
  ).toBeVisible({ timeout: WITHIN });
  await expect(
    b.locator('[data-testid^="project-repository-harness-"]'),
  ).toHaveCount(1);
  // SC-014: the harness mark survives a reload, in this window and the other.
  for (const page of [one, two]) {
    const group = await repositories(page);
    await expect(
      group.getByTestId(`project-repository-harness-${harnessLabel}`),
    ).toBeVisible();
    await expect(
      group.locator('[data-testid^="project-repository-harness-"]'),
    ).toHaveCount(1);
  }

  // repository_in_use: another project cannot take a repository this one has, and gains nothing.
  // The sidebar's add action is on the home page, not in Settings.
  await one.goto(`${WEB}/`);
  await one.getByTestId("add-project-action").click();
  await one
    .getByTestId("add-project-dialog")
    .getByRole("radio", { name: "Path on the daemon" })
    .click();
  await one.getByTestId("add-project-path").fill(other);
  await one
    .getByTestId("add-project-dialog")
    .getByRole("button", { name: "Add" })
    .click();
  await expect(
    one.getByTestId("project-header").filter({ hasText: basename(other) }),
  ).toBeVisible({ timeout: 70_000 });
  const c = await repositories(one, other);
  await c.getByRole("textbox").first().fill(SECOND);
  await c.getByRole("button", { name: "Add repository" }).click();
  await expect(
    c.locator('[data-testid^="project-repositories-failure-"]'),
  ).toHaveText("Another project already has that repository.");
  await expect(rows(c)).toHaveCount(1);
  const back = await repositories(one);

  // unknown_repository: a removal confirmed after the other window removed the same repository.
  await back
    .getByRole("button", { name: "Remove repository second-repo" })
    .click();
  const b2 = await repositories(two);
  await b2
    .getByRole("button", { name: "Remove repository second-repo" })
    .click();
  await two
    .getByTestId("repository-remove-dialog")
    .getByRole("button", { name: "Remove repository" })
    .click();
  await expect(rows(b2)).toHaveCount(1);
  await one
    .getByTestId("repository-remove-dialog")
    .getByRole("button", { name: "Remove repository" })
    .click();
  await expect(one.getByTestId("repository-remove-dialog")).toContainText(
    "That repository is not in the project any more.",
  );
  await one
    .getByTestId("repository-remove-dialog")
    .getByRole("button", { name: "Cancel" })
    .click();
  await expect(rows(back)).toHaveCount(1);

  // The other window's removal reached this one without a reload; a reload keeps it gone.
  await expect(back.getByTestId("project-repository-second-repo")).toHaveCount(
    0,
    { timeout: WITHIN },
  );
  // last_repository: the only repository cannot go, whichever it is (checked before the harness).
  await back
    .getByRole("button", { name: `Remove repository ${harnessLabel}` })
    .click();
  await one
    .getByTestId("repository-remove-dialog")
    .getByRole("button", { name: "Remove repository" })
    .click();
  await expect(one.getByTestId("repository-remove-dialog")).toContainText(
    "A project keeps at least one repository.",
  );
  await one
    .getByTestId("repository-remove-dialog")
    .getByRole("button", { name: "Cancel" })
    .click();
  await one.reload();
  const reloaded = await repositories(one);
  await expect(rows(reloaded)).toHaveCount(1);
  await expect(
    reloaded.getByTestId(`project-repository-harness-${harnessLabel}`),
  ).toBeVisible();
  // FR-095: no warnings until workspaces record them (M2).
  await expect(
    reloaded.locator('[data-testid^="project-warnings-"]'),
  ).toHaveText("No warnings.");
});

test("US12: a viewer reads the repositories and has no control", async ({
  page,
}) => {
  await signInAs(page, VIEWER, "viewer");
  // The stack's seeded project: the list and its harness mark show, with no control.
  const group = await repositories(page);
  await expect(rows(group)).toHaveCount(1);
  await expect(
    group.locator('[data-testid^="project-repository-harness-"]'),
  ).toHaveCount(1);
  await expect(group.getByRole("textbox")).toHaveCount(0);
  await expect(group.getByRole("button")).toHaveCount(0);
});
