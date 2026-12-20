// #2778 M1 (T001, US1, US2, FR-001 to FR-007, SC-004): coordinators in the web client against the
// real stack with the fake CLI. The owner creates `payments` over a registry project (shown with its
// repository count), sees it in the sidebar after a reload, starts it until `running`, writes a goal
// into its chat and sees the echo, edits its selection and removes it; each New dialog refusal is in
// words and changes nothing; the composer is closed with the state in words until it runs; a viewer
// reads the coordinator and has no changing control; no page text names a daemon. Chromium, Firefox
// and WebKit (playwright.stack.config.ts).
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { asIdentity, expect, invite, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const OWNER = { id: 7781, login: "cora", sub: "g-cora", email: "cora@example.test" };
const VIEWER = { id: 7782, login: "vik", sub: "g-vik", email: "vik@example.test" };

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, { idp: true, pathFirst: join(__dirname, "fake-cli") });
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
  await expect(page.getByTestId("sidebar-coordinators")).toBeVisible({ timeout: 60_000 });
}

/** The daemons' names as the snapshot lists them: none may show on a coordinator's page (FR-007). */
async function daemonNames(page: Page): Promise<string[]> {
  const names = await page.getByTestId("daemon-name").allTextContents().catch(() => []);
  return names.map((n) => n.trim()).filter((n) => n !== "");
}

test("US1, US2: create, reload, start, chat, edit, remove; refusals change nothing", async ({ page }) => {
  await signInAs(page, OWNER, "owner");
  const section = page.getByTestId("sidebar-coordinators");
  // FR-003: the empty section still offers New coordinator.
  await expect(section.getByText("No coordinators yet.")).toBeVisible();
  const daemons = await daemonNames(page);

  await page.getByTestId("new-coordinator-action").click();
  const dialog = page.getByTestId("new-coordinator-dialog");
  const projects = dialog.getByTestId("new-coordinator-projects").getByRole("checkbox");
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
  await expect(page.getByTestId("coordinator-state")).toHaveText("State: not started");
  // FR-006: the composer is closed with the state in words until the coordinator runs.
  await expect(page.getByTestId("coordinator-composer-disabled")).toHaveText("The chat is closed while the coordinator is not started.");

  // US1 s2: it survives a reload.
  await page.reload();
  await expect(page.getByTestId("coordinator-state")).toBeVisible({ timeout: 60_000 });
  const projectsText = (await page.getByTestId("coordinator-projects").textContent()) ?? "";
  expect(projectsText.length).toBeGreaterThan(0);

  // A duplicate name is refused by the orchestrator, in words, and creates nothing.
  await page.getByRole("button", { name: "Back" }).click();
  await expect(section.getByTestId("coordinator-row-payments")).toBeVisible({ timeout: 30_000 });
  await page.getByTestId("new-coordinator-action").click();
  await dialog.getByLabel("Name", { exact: true }).fill("payments");
  await projects.first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(failure).toHaveText("A coordinator with that name already exists.");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(section.getByRole("link")).toHaveCount(1);

  // US1 s1, US2 s1: started, it runs, and a goal reaches its session.
  await section.getByTestId("coordinator-row-payments").click();
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await expect(page.getByTestId("coordinator-state")).toHaveText("State: running", { timeout: 90_000 });
  await expect(page.getByTestId("transcript-view")).toBeVisible({ timeout: 60_000 });
  await page.getByLabel("Prompt", { exact: true }).fill("ship the payments goal");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByTestId("transcript-view")).toContainText("ship the payments goal", { timeout: 30_000 });

  // FR-007, SC-004: no daemon is named on the page.
  const text = await page.getByTestId("coordinator-page").innerText();
  for (const name of daemons) expect(text).not.toContain(name);

  // Edit the selection: the dialog keeps the ticks and saves.
  await page.getByRole("button", { name: "Edit projects" }).click();
  await expect(dialog.getByRole("checkbox", { checked: true }).first()).toBeVisible();
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toBeHidden();

  // Remove: the page leaves and the row goes.
  await page.getByRole("button", { name: "Remove", exact: true }).click();
  await page.getByTestId("coordinator-remove-dialog").getByRole("button", { name: "Remove coordinator" }).click();
  await expect(section.getByTestId("coordinator-row-payments")).toHaveCount(0, { timeout: 30_000 });
});

test("US1 s4: a viewer reads a coordinator and has no control that changes it", async ({ browser }) => {
  const owner = await browser.newPage();
  await signInAs(owner, OWNER, "owner");
  await owner.getByTestId("new-coordinator-action").click();
  const dialog = owner.getByTestId("new-coordinator-dialog");
  await dialog.getByLabel("Name", { exact: true }).fill("audit");
  await dialog.getByTestId("new-coordinator-projects").getByRole("checkbox").first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(owner.getByTestId("coordinator-page")).toBeVisible();

  const viewer = await (await browser.newContext()).newPage();
  await signInAs(viewer, VIEWER, "viewer");
  await expect(viewer.getByTestId("new-coordinator-action")).toHaveCount(0);
  await viewer.getByTestId("coordinator-row-audit").click();
  await expect(viewer.getByTestId("coordinator-read-only")).toBeVisible();
  await expect(viewer.getByTestId("coordinator-actions")).toHaveCount(0);
});
