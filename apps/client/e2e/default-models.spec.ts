// #2992 US1 to US4 (SC-005, SC-007): the default models of coordinators and workers, in a real browser:
// picked in Settings, taken by the next coordinator and its worker, named behind "Default" in the
// coordinator's view and dialog, and never shown for a session that was started before the change.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { createCoordinator, openSettings, provisionMock, signIn, startInLocale } from "./helpers";

const coordinators = (page: Page) => page.getByTestId("default-model-coordinator");
const workers = (page: Page) => page.getByTestId("default-model-worker");
const own = (page: Page) => page.getByTestId("coordinator-choices");
const newWorkers = (page: Page) => page.getByTestId("coordinator-worker-choices-shown");

const pick = async (page: Page, role: "coordinator" | "worker", model: string) => {
  await page.getByTestId(`default-model-${role}`).click();
  await page.getByTestId(`default-model-${role}-${model}`).click();
};

const back = async (page: Page) => {
  await page.getByTestId("settings-back").click();
  await expect(page.getByTestId("settings-page")).toHaveCount(0);
};

/** One of the mock's hooks (mock builds only). */
const mock = (page: Page, hook: string, ...args: unknown[]) =>
  page.evaluate(([h, a]) => (globalThis as unknown as { __micoldMock: Record<string, (...x: unknown[]) => void> }).__micoldMock[h as string]!(...(a as unknown[])), [hook, args] as const);

/** The page is no wider than the window. */
const fits = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);

test.beforeEach(({ page }) => page.emulateMedia({ reducedMotion: "reduce" }));

test("the defaults picked in Settings are what a new coordinator and its worker run on", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await signIn(page);
  await openSettings(page, "coordinators");
  await expect(coordinators(page)).toHaveText("Coordinators: Default");
  await expect(workers(page)).toHaveText("Workers: Default");
  await coordinators(page).click();
  await expect(page.getByRole("menuitem")).toHaveText(["Default", "Sonnet", "Opus", "Haiku"]);
  await page.getByTestId("default-model-coordinator-opus").click();
  await expect(coordinators(page)).toHaveText("Coordinators: Opus");
  await pick(page, "worker", "haiku");
  await expect(workers(page)).toHaveText("Workers: Haiku");
  const found = await new AxeBuilder({ page }).include('[data-testid="settings-body-coordinators"]').analyze();
  expect(found.violations.map((v) => v.id)).toEqual([]);
  await back(page);

  await createCoordinator(page, "payments");
  await expect(own(page)).toHaveText("Coordinator: model Default (Opus), effort Default");
  await expect(newWorkers(page)).toHaveText("New workers: model Default (Haiku), effort Default");
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await expect(own(page)).toHaveText("Coordinator: model Opus, effort Default");
  await mock(page, "startWorker", "coord-1");
  await page.getByTestId("coordinator-tab-children").click();
  await expect(page.getByTestId("coordinator-tab-body")).toContainText("Haiku");

  // The values are those of the installation: an open view follows a change, a running session does not.
  await mock(page, "pushChange", { kind: "default-models", defaultModels: { coordinator: "sonnet", worker: "opus" } });
  await expect(newWorkers(page)).toHaveText("New workers: model Default (Opus), effort Default");
  await expect(own(page)).toHaveText("Coordinator: model Opus, effort Default");
  await page.getByRole("button", { name: "Edit projects and models" }).click();
  await expect(page.getByTestId("coordinator-own-choices-model")).toHaveText("Model: Default (Sonnet)");
  await expect(page.getByTestId("coordinator-worker-choices-model")).toHaveText("Model: Default (Opus)");
  // A closer choice wins over the default.
  await page.getByTestId("coordinator-worker-choices-model").click();
  await expect(page.getByTestId("coordinator-worker-choices-model-default")).toHaveText("Default (Opus)");
  await page.getByTestId("coordinator-worker-choices-model-sonnet").click();
  await page.getByTestId("new-coordinator-submit").click();
  await expect(newWorkers(page)).toHaveText("New workers: model Sonnet, effort Default");
});

test("with both at Default everything reads as before, and stays so for a session started then", async ({ page }) => {
  await signIn(page);
  await createCoordinator(page, "payments");
  await expect(own(page)).toHaveText("Coordinator: model Default, effort Default");
  await expect(newWorkers(page)).toHaveText("New workers: model Default, effort Default");
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await expect(page.getByRole("button", { name: "Start", exact: true })).toHaveCount(0);
  await mock(page, "pushChange", { kind: "default-models", defaultModels: { coordinator: "opus", worker: null } });
  await expect(own(page)).toHaveText("Coordinator: model Default, effort Default");
});

test("a pick that is not saved keeps the value in force and says so", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "coordinators");
  await pick(page, "worker", "haiku");
  await expect(workers(page)).toHaveText("Workers: Haiku");
  await mock(page, "failSettingsSave", true);
  await pick(page, "worker", "opus");
  await expect(page.getByTestId("default-models-failure")).toContainText("The default model was not saved.");
  await expect(workers(page)).toHaveText("Workers: Haiku");
  await mock(page, "failSettingsSave", false);
  await pick(page, "worker", "default");
  await expect(workers(page)).toHaveText("Workers: Default");
  await expect(page.getByTestId("default-models-failure")).toHaveCount(0);
});

test("a viewer has no pickers and sees which default applies", async ({ page }) => {
  await signIn(page);
  await createCoordinator(page, "payments");
  await mock(page, "pushChange", { kind: "default-models", defaultModels: { coordinator: "opus", worker: "haiku" } });
  await provisionMock(page, "setRole", "viewer");
  await expect(own(page)).toHaveText("Coordinator: model Default (Opus), effort Default");
  await expect(newWorkers(page)).toHaveText("New workers: model Default (Haiku), effort Default");
  await page.getByTestId("coordinator-page").getByRole("button", { name: "Back" }).click();
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(page.getByTestId("settings-body-coordinators")).toHaveCount(0);
  await expect(coordinators(page)).toHaveCount(0);
});

test("a default is picked by keyboard alone and the focus comes back", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "coordinators");
  const chip = page.getByRole("button", { name: "Coordinators: Default" });
  await chip.focus();
  await page.keyboard.press("Enter");
  const opus = page.getByRole("menuitem", { name: "Opus" });
  await expect(opus).toBeVisible();
  await opus.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Coordinators: Opus" })).toBeVisible();
  await expect(page.getByRole("menuitem")).toHaveCount(0);
});

for (const { name, locale, dir, text } of [
  { name: "in English", locale: "en", dir: "ltr", text: "Workers: Haiku" },
  { name: "in Polish", locale: "pl", dir: "ltr", text: "Pracownicy: Haiku" },
  { name: "right to left", locale: "en", dir: "rtl", text: "Workers: Haiku" },
])
  test(`at 390 px, ${name}, the pickers wrap and nothing scrolls sideways`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await startInLocale(page, locale);
    await signIn(page);
    await page.evaluate((d) => document.documentElement.setAttribute("dir", d), dir);
    await openSettings(page, "coordinators");
    await pick(page, "worker", "haiku");
    await expect(workers(page)).toHaveText(text);
    expect(await fits(page)).toBe(true);
    const card = (await page.getByTestId("settings-default-models").boundingBox())!;
    for (const chip of [coordinators(page), workers(page)]) {
      const box = (await chip.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(card.x);
      expect(box.x + box.width).toBeLessThanOrEqual(card.x + card.width);
    }
  });
