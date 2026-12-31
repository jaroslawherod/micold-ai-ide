// #3247 US1-US3 (T014, T024): the coordinator's settings view, a task's settings dialog and the approval before
// a merge, with the keyboard, with touch on a phone, as an operator and as a viewer, against the fake backend.
// That the runtime merges
// by the value is `crates/micold-orchestrator/tests/hold_and_first/settings_e2e.rs`.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { addProject, boardTask, createCoordinator, openAllSessions, provisionMock, pushChange, signInToDesk, withCoordinatorSettings } from "./helpers";

const WIDE = { width: 1280, height: 900 };
const PHONE = { width: 390, height: 844 };
const RULES = ["color-contrast", "button-name", "label", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr"];
const OWNER_ONLY = "Only an owner can change the approval before a merge.";

const option = (page: Page, value: "default" | "required" | "not_required") => page.getByTestId(`coordinator-approval-${value}`);
const source = (page: Page) => page.getByTestId("coordinator-approval-source");
const confirmDialog = (page: Page) => page.getByTestId("approval-confirm");
const autoFix = (page: Page) => page.getByRole("switch", { name: "Fix failed checks and conflicts automatically" });
const taskDialog = (page: Page) => page.getByTestId("task-settings-dialog");
const taskOption = (page: Page, value: "default" | "required" | "not_required") => page.getByTestId(`task-setting-approval-${value}`);

async function desk(page: Page, size = WIDE) {
  await page.setViewportSize(size);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "cfg-c");
}

async function press(page: Page, target: Locator, key: "Enter" | "Space" = "Enter") {
  await target.focus();
  await page.keyboard.press(key);
}

/** From the coordinator's page: two presses to the view. */
async function keyboardToSettings(page: Page) {
  await press(page, page.getByTestId("desk-menu"));
  await press(page, page.getByTestId("desk-open-settings"));
  await expect(page.getByTestId("coordinator-settings")).toBeVisible();
}

async function mergesWithoutApproval(page: Page) {
  await withCoordinatorSettings(page, async () => {
    await option(page, "not_required").click();
    await page.getByTestId("approval-confirm-confirm").click();
    await expect(option(page, "not_required")).toBeChecked();
  });
}

/** Ticks the added project in the coordinator's selection and saves. */
async function selectAddedProject(page: Page) {
  await page.getByTestId("desk-menu").click();
  await page.getByTestId("coordinator-edit").click();
  const dialog = page.getByTestId("new-coordinator-dialog");
  await dialog.getByRole("checkbox", { name: /web/ }).click();
  await dialog.getByTestId("new-coordinator-submit").click();
}

async function axe(page: Page, testID: string) {
  const result = await new AxeBuilder({ page }).include(`[data-testid="${testID}"]`).withRules(RULES).analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
}

async function insideWindow(target: Locator, width: number) {
  const box = (await target.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(width);
}

test("the value is changed with the keyboard in three presses, and says where it comes from (SC-004)", async ({ page }) => {
  await desk(page);
  await keyboardToSettings(page);
  await expect(option(page, "default")).toBeChecked();
  await expect(option(page, "default")).toHaveText("Default (Required)");
  await expect(source(page)).toHaveText("From the project's settings.");
  await press(page, option(page, "required"), "Space");
  await expect(option(page, "required")).toBeChecked();
  await expect(source(page)).toHaveText("Set for this coordinator.");
  await axe(page, "coordinator-settings");
});

test("not required asks first with the keyboard; dismissed, the stored value stays", async ({ page }) => {
  await desk(page);
  await keyboardToSettings(page);
  await press(page, option(page, "not_required"), "Space");
  await expect(page.getByTestId("approval-confirm-projects")).toContainText("acme-org/app");
  await axe(page, "approval-confirm");
  await page.keyboard.press("Escape");
  await expect(confirmDialog(page)).toHaveCount(0);
  await expect(option(page, "default")).toBeChecked();
  await press(page, option(page, "not_required"), "Space");
  await press(page, page.getByTestId("approval-confirm-confirm"));
  await expect(confirmDialog(page)).toHaveCount(0);
  await expect(option(page, "not_required")).toBeChecked();
  await expect(source(page)).toHaveText("Set for this coordinator.");
});

test("an operator reads why the approval is off, and changes the rest", async ({ page }) => {
  await desk(page);
  await provisionMock(page, "setRole", "operator");
  await withCoordinatorSettings(page, async () => {
    for (const value of ["default", "required", "not_required"] as const) await expect(option(page, value)).toBeDisabled();
    await expect(page.getByTestId("coordinator-approval-reason")).toHaveText(OWNER_ONLY);
    await expect(autoFix(page)).toBeEnabled();
    await axe(page, "coordinator-settings");
  });
});

test("a viewer reads the values and changes none", async ({ page }) => {
  await desk(page);
  await provisionMock(page, "setRole", "viewer");
  await withCoordinatorSettings(page, async () => {
    await expect(option(page, "default")).toBeChecked();
    for (const value of ["default", "required", "not_required"] as const) await expect(option(page, value)).toBeDisabled();
    await expect(autoFix(page)).toBeDisabled();
    await expect(source(page)).toHaveText("From the project's settings.");
  });
});

// A task past To do: on a phone its column takes a press too, the longest way to its settings.
test("a task's settings open and its approval is set with the keyboard in three presses (SC-004)", async ({ page }) => {
  await desk(page);
  await pushChange(page, boardTask("a", "ci", 0));
  await press(page, page.getByTestId("coordinator-tab-kanban"));
  await press(page, page.getByTestId("task-settings-a"));
  await expect(taskDialog(page)).toContainText("Task settings: task a");
  await expect(taskOption(page, "default")).toBeChecked();
  await expect(taskOption(page, "default")).toHaveText("Default (Required)");
  await axe(page, "task-settings-dialog");
  await press(page, taskOption(page, "required"), "Space");
  await expect(taskOption(page, "required")).toBeChecked();
  await expect(page.getByTestId("task-setting-approval-source")).toHaveText("Set for this task.");
  await press(page, page.getByTestId("task-settings-close"));
  await expect(taskDialog(page)).toHaveCount(0);
});

test("adding a project to a coordinator that merges without approval asks, and names it (US3 3)", async ({ page }) => {
  await desk(page);
  await mergesWithoutApproval(page);
  await openAllSessions(page);
  await addProject(page, "url", "https://github.com/acme-org/web");
  await page.getByRole("button", { name: "Coordinators" }).click();
  await page.getByTestId("coordinator-row-cfg-c").click();
  await selectAddedProject(page);
  const added = page.getByTestId("approval-confirm-projects");
  await expect(added).toContainText("Added projects");
  await expect(added).toContainText("web");
  await expect(added).not.toContainText("acme-org/app");
  await page.getByTestId("approval-confirm-confirm").click();
  await expect(confirmDialog(page)).toHaveCount(0);
  await expect(page.getByTestId("new-coordinator-dialog")).toHaveCount(0);
  await page.getByRole("button", { name: "Details" }).click();
  await expect(page.getByTestId("coordinator-projects")).toContainText("web");
});

test("an operator cannot add a project to such a coordinator", async ({ page }) => {
  await desk(page);
  await mergesWithoutApproval(page);
  await openAllSessions(page);
  await addProject(page, "url", "https://github.com/acme-org/web");
  await page.getByRole("button", { name: "Coordinators" }).click();
  await page.getByTestId("coordinator-row-cfg-c").click();
  await provisionMock(page, "setRole", "operator");
  await selectAddedProject(page);
  await expect(page.getByTestId("new-coordinator-failure")).toContainText(OWNER_ONLY);
  await expect(confirmDialog(page)).toHaveCount(0);
});

test.describe("on a touch phone", () => {
  test.use({ hasTouch: true });

  test("the value is changed in three taps and a confirmation, all inside the window", async ({ page }) => {
    await desk(page, PHONE);
    await page.getByTestId("desk-menu").tap();
    await page.getByTestId("desk-open-settings").tap();
    await insideWindow(page.getByTestId("coordinator-settings"), PHONE.width);
    for (const value of ["default", "required", "not_required"] as const) await insideWindow(option(page, value), PHONE.width);
    await axe(page, "coordinator-settings");
    await option(page, "not_required").tap();
    await insideWindow(confirmDialog(page), PHONE.width);
    await page.getByTestId("approval-confirm-confirm").tap();
    await expect(option(page, "not_required")).toBeChecked();
    await page.getByTestId("desk-view-back").tap();
    await expect(page.getByTestId("coordinator-settings")).toHaveCount(0);
  });

  test("a task's approval is set after four taps, inside the window", async ({ page }) => {
    await desk(page, PHONE);
    await pushChange(page, boardTask("a", "ci", 0));
    await page.getByTestId("desk-menu").tap();
    await page.getByTestId("desk-open-board").tap();
    await page.locator('[data-testid$="-show-ci"]').tap();
    await page.getByTestId("task-settings-a").tap();
    await insideWindow(taskDialog(page), PHONE.width);
    for (const value of ["default", "required", "not_required"] as const) await insideWindow(taskOption(page, value), PHONE.width);
    await axe(page, "task-settings-dialog");
    await taskOption(page, "not_required").tap();
    await insideWindow(confirmDialog(page), PHONE.width);
    await page.getByTestId("approval-confirm-confirm").tap();
    await expect(confirmDialog(page)).toHaveCount(0);
    await expect(taskOption(page, "not_required")).toBeChecked();
    await page.getByTestId("task-settings-close").tap();
    await expect(taskDialog(page)).toHaveCount(0);
  });
});

// T030: the pace.
const pace = (page: Page, name: "max_ci_bounces" | "max_waiting_in_plan" | "review_reminder_hours") => page.getByTestId(`coordinator-${name}`);

test("the pace is set and removed with the keyboard, and the keyboard stays in its field", async ({ page }) => {
  await desk(page);
  await keyboardToSettings(page);
  const limit = pace(page, "max_ci_bounces");
  await limit.fill("21");
  await expect(page.getByTestId("coordinator-max_ci_bounces-note")).toContainText("Enter a whole number from 1 to 20");
  await limit.fill("5");
  await limit.press("Enter");
  await expect(page.getByTestId("coordinator-max_ci_bounces-source")).toHaveText("Set for this coordinator.");
  await expect(limit).toBeFocused();
  await press(page, page.getByTestId("coordinator-max_ci_bounces-default"));
  await expect(limit).toHaveValue("");
  await expect(limit).toBeFocused();
  await press(page, page.getByTestId("coordinator-auto_start-on"), "Space");
  await expect(page.getByTestId("coordinator-auto_start-on")).toBeChecked();
  await axe(page, "coordinator-settings");
});

test("a task's limit of failed attempts is set in its dialog, and its card counts against it", async ({ page }) => {
  await desk(page);
  await pushChange(page, boardTask("a", "ci", 0, { bounces: 1 }));
  await page.getByTestId("coordinator-tab-kanban").click();
  await expect(page.getByTestId("task-bounces-a")).toContainText("1/3");
  await page.getByTestId("task-settings-a").click();
  const limit = page.getByTestId("task-setting-max_ci_bounces");
  await limit.fill("1");
  await limit.press("Enter");
  await expect(page.getByTestId("task-setting-max_ci_bounces-source")).toHaveText("Set for this task.");
  await axe(page, "task-settings-dialog");
  await page.getByTestId("task-settings-close").click();
  await expect(page.getByTestId("task-bounces-a")).toContainText("1/1");
});

for (const scheme of ["light", "dark"] as const) {
  test(`the pace fits a narrow window, ${scheme}`, async ({ page }, info) => {
    await desk(page, PHONE);
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("desk-open-settings").click();
    for (const name of ["max_ci_bounces", "max_waiting_in_plan", "review_reminder_hours"] as const) {
      await insideWindow(pace(page, name), PHONE.width);
      await insideWindow(page.getByTestId(`coordinator-${name}-default`), PHONE.width);
    }
    await page.getByTestId("coordinator-review_reminder_hours-source").scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath(`pace-${scheme}.png`) });
    await axe(page, "coordinator-settings");
  });
}
