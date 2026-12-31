// #2992 US1 to US4 (SC-005, SC-007): the default models of coordinators and workers, in a real browser:
// picked in Settings, taken by the next coordinator and its worker, named behind "Default" in the
// coordinator's view and dialog, and never shown for a session that was started before the change.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { createCoordinator, openDeskPart, openSettings, provisionMock, pushChange, signInToDesk, startInLocale, withCoordinatorSettings, withDetails } from "./helpers";

/** A started coordinator: its own word, or its conversation's run state (3069 FR-023). */
const RUNNING = /^(running|Running|Idle)$/;

const coordinators = (page: Page) => page.getByTestId("default-model-coordinator");
const workers = (page: Page) => page.getByTestId("default-model-worker");
const own = (page: Page) => page.getByTestId("coordinator-choices");
const newWorkers = (page: Page) => page.getByTestId("coordinator-settings-worker-model");

const pick = async (page: Page, role: "coordinator" | "worker", model: string) => {
  await page.getByTestId(`default-model-${role}`).click();
  await page.getByTestId(`default-model-${role}-${model}`).click();
};

const back = async (page: Page) => {
  await page.getByTestId("settings-back").click();
  await expect(page.getByTestId("settings-page")).toHaveCount(0);
};

/** An item of the selected coordinator's menu. */
const fromMenu = async (page: Page, item: string) => {
  await page.getByTestId("desk-menu").click();
  await page.getByTestId(item).click();
};

const start = async (page: Page) => {
  await fromMenu(page, "coordinator-start");
  await expect(page.getByTestId("coordinator-state")).toHaveText(RUNNING);
};

/** One of the mock's hooks (mock builds only). */
const mock = (page: Page, hook: string, ...args: unknown[]) =>
  page.evaluate(([h, a]) => (globalThis as unknown as { __micoldMock: Record<string, (...x: unknown[]) => void> }).__micoldMock[h as string]!(...(a as unknown[])), [hook, args] as const);

/** The page is no wider than the window. */
const fits = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);

test.beforeEach(({ page }) => page.emulateMedia({ reducedMotion: "reduce" }));

test("the defaults picked in Settings are what a new coordinator and its worker run on", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await signInToDesk(page);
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
  await withDetails(page, () => expect(own(page)).toHaveText("Coordinator: model Default (Opus), effort Default"));
  await withCoordinatorSettings(page, () => expect(newWorkers(page)).toHaveText("Model: Default (Haiku)"));
  await start(page);
  await withDetails(page, () => expect(own(page)).toHaveText("Coordinator: model Opus, effort Default"));
  await mock(page, "startWorker", "coord-1");
  await openDeskPart(page, "children");
  await expect(page.getByTestId("coordinator-tab-body")).toContainText("Haiku");

  // The values are those of the installation: an open view follows a change, a running session does not.
  await withCoordinatorSettings(page, async () => {
    await pushChange(page, { kind: "default-models", defaultModels: { coordinator: "sonnet", worker: "opus" } });
    await expect(newWorkers(page)).toHaveText("Model: Default (Opus)");
  });
  await withDetails(page, () => expect(own(page)).toHaveText("Coordinator: model Opus, effort Default"));
  await fromMenu(page, "coordinator-edit");
  await expect(page.getByTestId("coordinator-own-choices-model")).toHaveText("Model: Default (Sonnet)");
  await expect(page.getByTestId("coordinator-worker-choices-model")).toHaveText("Model: Default (Opus)");
  // A closer choice wins over the default.
  await page.getByTestId("coordinator-worker-choices-model").click();
  await expect(page.getByTestId("coordinator-worker-choices-model-default")).toHaveText("Default (Opus)");
  await page.getByTestId("coordinator-worker-choices-model-sonnet").click();
  await page.getByTestId("new-coordinator-submit").click();
  await expect(page.getByTestId("new-coordinator-dialog")).toHaveCount(0);
  await withCoordinatorSettings(page, () => expect(newWorkers(page)).toHaveText("Model: Sonnet"));
});

test("with both at Default everything reads as before, and stays so for a session started then", async ({ page }) => {
  await signInToDesk(page);
  await createCoordinator(page, "payments");
  await withDetails(page, () => expect(own(page)).toHaveText("Coordinator: model Default, effort Default"));
  await withCoordinatorSettings(page, () => expect(newWorkers(page)).toHaveText("Model: Default"));
  await start(page);
  await pushChange(page, { kind: "default-models", defaultModels: { coordinator: "opus", worker: null } });
  await withDetails(page, () => expect(own(page)).toHaveText("Coordinator: model Default, effort Default"));
});

test("a pick that is not saved keeps the value in force and says so", async ({ page }) => {
  await signInToDesk(page);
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
  await signInToDesk(page);
  await createCoordinator(page, "payments");
  await pushChange(page, { kind: "default-models", defaultModels: { coordinator: "opus", worker: "haiku" } });
  await provisionMock(page, "setRole", "viewer");
  await withDetails(page, () => expect(own(page)).toHaveText("Coordinator: model Default (Opus), effort Default"));
  await withCoordinatorSettings(page, () => expect(newWorkers(page)).toHaveText("Model: Default (Haiku)"));
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(page.getByTestId("settings-body-coordinators")).toHaveCount(0);
  await expect(coordinators(page)).toHaveCount(0);
});

test("a default is picked by keyboard from its chip and the focus comes back", async ({ page }) => {
  await signInToDesk(page);
  await openSettings(page, "coordinators");
  const chip = page.getByRole("button", { name: "Coordinators: Default" });
  await chip.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: "Default" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("menuitem", { name: "Opus" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Coordinators: Opus" })).toBeFocused();
});

for (const { name, locale, dir, text, width = 390 } of [
  { name: "in English", locale: "en", dir: "ltr", text: "Workers: Haiku" },
  { name: "in Polish", locale: "pl", dir: "ltr", text: "Pracownicy: Haiku" },
  { name: "right to left", locale: "en", dir: "rtl", text: "Workers: Haiku" },
  { name: "right to left, narrower", locale: "en", dir: "rtl", text: "Workers: Haiku", width: 360 },
])
  test(`at ${width} px, ${name}, the pickers wrap and nothing scrolls sideways`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await startInLocale(page, locale);
    await signInToDesk(page);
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
    await back(page);
    await createCoordinator(page, "payments");
    await withCoordinatorSettings(page, async () => {
      await expect(newWorkers(page)).toContainText("(Haiku)");
      await expect(newWorkers(page)).toBeInViewport({ ratio: 1 });
    });
    await withDetails(page, async () => {
      // The panel keeps its width also where its button stands near the left edge: it was 91 px (#3072).
      await expect.poll(async () => (await page.getByTestId("bar-details-panel").boundingBox())!.width).toBeGreaterThan(280);
    });
    expect(await fits(page)).toBe(true);
  });
