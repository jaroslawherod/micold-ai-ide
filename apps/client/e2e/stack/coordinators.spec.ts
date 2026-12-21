// #2778 M1 (T001, US1, US2, FR-001 to FR-007, SC-004): coordinators in the web client against the
// real stack with the fake CLI. The owner creates `payments` over a registry project (shown with its
// repository count), sees it in the sidebar after a reload, starts it until `running`, writes a goal
// into its chat and sees the echo, edits its selection and removes it; each New dialog refusal is in
// words and changes nothing; the composer is closed with the state in words until it runs; a viewer
// reads the coordinator and has no changing control; no page text names a daemon. Chromium, Firefox
// and WebKit (playwright.stack.config.ts).
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { type Page } from "@playwright/test";
import { asIdentity, expect, invite, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const OWNER = {
  id: 7781,
  login: "cora",
  sub: "g-cora",
  email: "cora@example.test",
};
const VIEWER = {
  id: 7782,
  login: "vik",
  sub: "g-vik",
  email: "vik@example.test",
};

let stack: Stack;
/** A second registry project (a local repository), so an edit can change a tick (US7 s1). */
let second: string;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, {
    idp: true,
    pathFirst: join(__dirname, "fake-cli"),
  });
  second = mkdtempSync(join(tmpdir(), "micold-e2e-coord-"));
  const git = (...args: string[]) =>
    execFileSync(
      "git",
      ["-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", ...args],
      { cwd: second },
    );
  git("init", "-q", "-b", "main");
  git("commit", "-q", "--allow-empty", "-m", "start");
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
  if (second) rmSync(second, { recursive: true, force: true });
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
  await expect(page.getByTestId("sidebar-coordinators")).toBeVisible({
    timeout: 60_000,
  });
}

/** The daemons' names as the sidebar shows them (each daemon row's header starts with its name):
 *  none may show on a coordinator's page (FR-007). The stack has one daemon, so the list is never empty. */
async function daemonNames(page: Page): Promise<string[]> {
  const headers = page.getByTestId("daemon-header");
  await expect(headers.first()).toBeVisible({ timeout: 60_000 });
  const names = (
    await headers.locator(":scope > *:first-child").allInnerTexts()
  )
    .map((n) => n.trim())
    .filter((n) => n !== "");
  expect(names.length).toBeGreaterThan(0);
  return names;
}

/** Every text the state line shows from now on, in order, so a progression can be checked. */
async function recordStates(page: Page): Promise<() => Promise<string[]>> {
  await page.evaluate(() => {
    const seen: string[] = [];
    (window as unknown as { __states: string[] }).__states = seen;
    const note = () => {
      const text =
        document.querySelector('[data-testid="coordinator-state"]')
          ?.textContent ?? "";
      if (text !== "" && seen[seen.length - 1] !== text) seen.push(text);
    };
    note();
    new MutationObserver(note).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  });
  return () =>
    page.evaluate(() => (window as unknown as { __states: string[] }).__states);
}

test("US1, US2: create, reload, start, chat, edit, remove; refusals change nothing", async ({
  page,
}) => {
  await signInAs(page, OWNER, "owner");
  const section = page.getByTestId("sidebar-coordinators");
  // FR-003: the empty section still offers New coordinator.
  await expect(section.getByText("No coordinators yet.")).toBeVisible();
  const daemons = await daemonNames(page);
  await page.getByTestId("add-project-action").click();
  await page
    .getByTestId("add-project-dialog")
    .getByRole("radio", { name: "Path on the daemon" })
    .click();
  await page.getByTestId("add-project-path").fill(second);
  await page
    .getByTestId("add-project-dialog")
    .getByRole("button", { name: "Add" })
    .click();
  await expect(
    page.getByTestId("project-header").filter({ hasText: basename(second) }),
  ).toBeVisible({ timeout: 70_000 });

  await page.getByTestId("new-coordinator-action").click();
  const dialog = page.getByTestId("new-coordinator-dialog");
  const projects = dialog
    .getByTestId("new-coordinator-projects")
    .getByRole("checkbox");
  await expect(projects.first()).toBeVisible({ timeout: 30_000 });
  await expect(projects.first()).toHaveAccessibleName(/\(1 repository\)$/);
  const failure = dialog.getByTestId("new-coordinator-failure");
  // US1 s3: an empty name and no project ticked are refused in words; nothing is created.
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(failure).toHaveText("Give the coordinator a name.");
  await dialog.getByLabel("Name", { exact: true }).fill("payments");
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(failure).toHaveText("Tick at least one project.");
  await projects.first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(page.getByTestId("coordinator-page")).toBeVisible();
  await expect(page.getByTestId("coordinator-state")).toHaveText(
    "State: not started",
  );
  // FR-006: the composer is closed with the state in words until the coordinator runs.
  await expect(page.getByTestId("coordinator-composer-disabled")).toHaveText(
    "The chat is closed while the coordinator is not started.",
  );

  // US1 s2: it survives a reload with the same selection and state.
  const before = {
    projects: await page.getByTestId("coordinator-projects").innerText(),
    state: await page.getByTestId("coordinator-state").innerText(),
  };
  expect(before.projects).not.toBe("");
  await page.reload();
  await expect(page.getByTestId("coordinator-state")).toHaveText(before.state, {
    timeout: 60_000,
  });
  await expect(page.getByTestId("coordinator-projects")).toHaveText(
    before.projects,
  );

  // A duplicate name is refused by the orchestrator, in words, and creates nothing.
  await page.getByRole("button", { name: "Back" }).click();
  await expect(section.getByTestId("coordinator-row-payments")).toBeVisible({
    timeout: 30_000,
  });
  await page.getByTestId("new-coordinator-action").click();
  await dialog.getByLabel("Name", { exact: true }).fill("payments");
  await projects.first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(failure).toHaveText(
    "A coordinator with that name already exists.",
  );
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(section.getByRole("link")).toHaveCount(1);

  // US1 s1, US2 s1: started, it runs, and a goal reaches its session.
  await section.getByTestId("coordinator-row-payments").click();
  await expect(page.getByTestId("coordinator-state")).toHaveText(
    "State: not started",
  );
  const states = await recordStates(page);
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await expect(page.getByTestId("coordinator-state")).toHaveText(
    "State: running",
    { timeout: 90_000 },
  );
  // US1 s1: from not started, through starting where the runtime reports it, to running; nothing else.
  const seen = await states();
  expect(seen[0]).toBe("State: not started");
  expect(seen[seen.length - 1]).toBe("State: running");
  expect(
    seen.filter(
      (s) =>
        !["State: not started", "State: starting", "State: running"].includes(
          s,
        ),
    ),
  ).toEqual([]);
  await expect(page.getByTestId("coordinator-composer-disabled")).toHaveCount(
    0,
  );
  await expect(page.getByTestId("transcript-view")).toBeVisible({
    timeout: 60_000,
  });
  await page
    .getByLabel("Prompt", { exact: true })
    .fill("ship the payments goal");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByTestId("transcript-view")).toContainText(
    "ship the payments goal",
    { timeout: 30_000 },
  );

  // FR-007, SC-004: no daemon is named on the page. The transcript is left out: it is the agent's
  // own conversation, whose prompt names the projects by identity (D19).
  const whole = await page.getByTestId("coordinator-page").innerText();
  const text = whole.replace(
    await page.getByTestId("transcript-view").innerText(),
    "",
  );
  for (const name of daemons) expect(text).not.toContain(name);

  // US7 s1, FR-043: change a tick, save, reload; the new selection is kept.
  const chosen = before.projects;
  await page.getByRole("button", { name: "Edit projects" }).click();
  const boxes = dialog
    .getByTestId("new-coordinator-projects")
    .getByRole("checkbox");
  await expect(boxes).toHaveCount(2, { timeout: 30_000 });
  await expect(dialog.getByRole("checkbox", { checked: true })).toHaveCount(1);
  await dialog.getByRole("checkbox", { checked: false }).click();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId("coordinator-projects")).not.toHaveText(
    chosen,
    { timeout: 30_000 },
  );
  const edited = await page.getByTestId("coordinator-projects").innerText();
  expect(edited.split(", ")).toHaveLength(2);
  expect(edited.split(", ")).toContain(chosen);
  await page.reload();
  await expect(page.getByTestId("coordinator-projects")).toHaveText(edited, {
    timeout: 60_000,
  });

  // Remove: the page leaves and the row goes.
  await page.getByRole("button", { name: "Remove", exact: true }).click();
  await page
    .getByTestId("coordinator-remove-dialog")
    .getByRole("button", { name: "Remove coordinator" })
    .click();
  await expect(section.getByTestId("coordinator-row-payments")).toHaveCount(0, {
    timeout: 30_000,
  });
});

test("US1 s4: a viewer reads a coordinator and has no control that changes it", async ({
  browser,
}) => {
  const owner = await browser.newPage();
  await signInAs(owner, OWNER, "owner");
  await owner.getByTestId("new-coordinator-action").click();
  const dialog = owner.getByTestId("new-coordinator-dialog");
  await dialog.getByLabel("Name", { exact: true }).fill("audit");
  await dialog
    .getByTestId("new-coordinator-projects")
    .getByRole("checkbox")
    .first()
    .click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(owner.getByTestId("coordinator-page")).toBeVisible();

  const viewer = await (await browser.newContext()).newPage();
  await signInAs(viewer, VIEWER, "viewer");
  await expect(viewer.getByTestId("new-coordinator-action")).toHaveCount(0);
  await viewer.getByTestId("coordinator-row-audit").click();
  await expect(viewer.getByTestId("coordinator-read-only")).toBeVisible();
  await expect(viewer.getByTestId("coordinator-actions")).toHaveCount(0);
  // FR-006: the viewer's chat is closed too, with the state in words, and no prompt field.
  await expect(viewer.getByTestId("coordinator-composer-disabled")).toHaveText(
    "The chat is closed while the coordinator is not started.",
  );
  await expect(viewer.getByLabel("Prompt", { exact: true })).toHaveCount(0);
});
