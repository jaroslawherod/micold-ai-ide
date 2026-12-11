// 2174 T026 (US8 scenarios 2-3, FR-027, FR-028): in an agent session the composer stays at the bottom
// of the pane while a long transcript scrolls above it; the effort chip sits beside Send, with the
// send hint. The mock's first session of a location is an agent session (fixture.ts).
import { expect, test, type Locator, type Page } from "@playwright/test";
import { pickFromComposerMenu, signIn } from "./helpers";

const inViewport = async (page: Page, el: Locator) => {
  const box = await el.boundingBox();
  const height = page.viewportSize()!.height;
  return !!box && box.y >= 0 && box.y + box.height <= height;
};

test("the composer stays in the viewport while a long transcript scrolls", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const composer = page.getByTestId("composer");
  await expect(composer).toBeVisible();
  // A prompt of 120 lines makes the transcript far taller than the pane.
  const long = Array.from({ length: 120 }, (_, i) => `line ${i + 1}`).join("\n");
  await page.getByLabel("Prompt", { exact: true }).fill(long);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll).toContainText("line 120");
  expect(await scroll.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
  expect(await inViewport(page, composer)).toBe(true);
  // The transcript follows the newest entry after a send (Review A M1b F2).
  await expect.poll(() => scroll.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight)).toBeLessThanOrEqual(48);

  await scroll.evaluate((el) => (el.scrollTop = 0));
  expect(await inViewport(page, composer)).toBe(true);
  await scroll.evaluate((el) => (el.scrollTop = el.scrollHeight));
  expect(await inViewport(page, composer)).toBe(true);

  // The model, effort and mode chips show below the bar in that order without the menu (#2344 FR-001, FR-002).
  const actions = page.getByTestId("composer-actions");
  const xs = [];
  for (const id of ["model-chip", "effort-chip", "mode-chip"]) {
    await expect(actions.getByTestId(id)).toBeVisible();
    xs.push((await actions.getByTestId(id).boundingBox())!.x);
  }
  expect(xs).toEqual([...xs].sort((a, b) => a - b));
  // The hint shows while the field is focused.
  await expect(page.getByTestId("composer-bar").getByTestId("composer-send")).toBeVisible();
  await page.getByLabel("Prompt", { exact: true }).focus();
  await expect(page.getByTestId("composer-hint")).toHaveText(/^Enter to send, (Alt|Option)\+Enter for a new line$/);
});

test("in a short window the session pane scrolls as a whole, so Send stays reachable", async ({ page }) => {
  // Review A M1b F3: below the session's least height nothing is cut off.
  await page.setViewportSize({ width: 1280, height: 420 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const pane = page.getByTestId("session-scroll");
  await expect(page.getByTestId("composer")).toBeAttached();
  expect(await pane.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
  await page.getByTestId("composer-send").scrollIntoViewIfNeeded();
  expect(await inViewport(page, page.getByTestId("composer-send"))).toBe(true);
});

test("the effort chip opens its choices; Escape closes them", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const chip = page.getByTestId("effort-chip");
  await chip.click();
  await expect(page.getByRole("menuitem", { name: "Max" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menuitem", { name: "Max" })).toHaveCount(0);
  await expect(chip).toBeFocused();
  await chip.click();
  await page.getByRole("menuitem", { name: "Max" }).click();
  await expect(chip).toHaveText("Effort: Max");
  // The keyboard returns to the chip after a pick (Review A M1b F4; closes TDD-F3's ChoiceChip case).
  await expect(chip).toBeFocused();
});

// #2296 US4: the "+" menu holds attach, slash commands and expand (mode and effort moved to chips, #2344); today Send has no chevron.
test("the + menu lists the composer's actions and Send has no options chevron", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByTestId("composer-menu").click();
  for (const item of ["attach", "commands", "expand"]) await expect(page.getByTestId(`composer-menu-${item}`)).toBeVisible();
  for (const item of ["mode", "effort"]) await expect(page.getByTestId(`composer-menu-${item}`)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("composer-menu-attach")).toHaveCount(0);
  await expect(page.getByTestId("composer-send-options")).toHaveCount(0);
  await expect(page.getByTestId("composer-bar").getByTestId("composer-expand")).toBeVisible();
  // Slash commands from the menu open the command list.
  await pickFromComposerMenu(page, "commands");
  await expect(page.getByLabel("Prompt", { exact: true })).toHaveValue("/");
});
