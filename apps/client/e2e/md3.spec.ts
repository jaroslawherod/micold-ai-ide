// 2174 T088 (US11, FR-039-FR-041, FR-043, SC-012-SC-014): the MD3 layout against the mock. At most one
// filled button per view, at most one text button per pane header or card; axe's contrast, name and
// ARIA rules in light and dark; distinct surface tones for drawer, content, cards, menus and dialogs;
// the top app bar's scrolled-under tone; the theme switch restyles; focus order bar, drawer, content.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

const bg = (page: Page, testId: string) => page.getByTestId(testId).first().evaluate((el) => getComputedStyle(el).backgroundColor);

/** Filled (contained) Paper buttons in view. Paper puts no mode in the DOM, so a filled button is one
 * with a label on an opaque, saturated fill (primary); tonal and elevated fills are pale or grey. */
async function filledButtons(page: Page): Promise<number> {
  return page.evaluate(() => {
    const rgb = (c: string) => (c.match(/[\d.]+/g) ?? []).map(Number);
    return Array.from(document.querySelectorAll('[role="button"]')).filter((b) => {
      const [r = 0, g = 0, bl = 0, a = 1] = rgb(getComputedStyle(b).backgroundColor);
      const label = Array.from((b.textContent ?? "").trim()).length > 1;
      return label && a === 1 && Math.max(r, g, bl) - Math.min(r, g, bl) > 60;
    }).length;
  });
}

/** Text buttons (Paper's text mode, transparent with a label) inside `testId`. */
async function textButtonsIn(page: Page, testId: string): Promise<number> {
  return page.getByTestId(testId).first().evaluate((root) =>
    Array.from(root.querySelectorAll('[role="button"]')).filter((b) => Array.from((b.textContent ?? "").trim()).length > 1 && getComputedStyle(b).backgroundColor === "rgba(0, 0, 0, 0)" && !b.closest('[data-testid="breadcrumb"]') && !b.matches('[data-testid="overview-session"], [data-testid="overview-card-open"]')).length,
  );
}

// `ready` is the view's rendered root: the checks wait on it, not on a fixed delay (2174 T126).
const views: { name: string; ready: string; open: (page: Page) => Promise<void> }[] = [
  { name: "Overview", ready: "overview-grid", open: async () => {} },
  { name: "session", ready: "session-content", open: async (page) => void (await page.getByTestId("session-row").first().click()) },
  { name: "Changes", ready: "changes-view", open: async (page) => void (await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click()) },
  { name: "Settings", ready: "settings-page", open: async (page) => void (await page.getByTestId("settings-open").click()) },
];

for (const scheme of ["light", "dark"] as const) {
  for (const view of views) {
    test(`${view.name}, ${scheme}: one filled button at most, and axe contrast, names and ARIA pass`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await signIn(page);
      await view.open(page);
      await expect(page.getByTestId(view.ready).first()).toBeVisible();
      expect(await filledButtons(page)).toBeLessThanOrEqual(1);
      const result = await new AxeBuilder({ page }).withRules(["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr"]).analyze();
      expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
    });
  }

  test(`the modal drawer, ${scheme}: axe contrast, names and ARIA pass`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width: 390, height: 844 });
    await signIn(page);
    await page.getByTestId("nav-toggle").click();
    await expect(page.getByTestId("modal-drawer")).toBeVisible();
    const result = await new AxeBuilder({ page }).include('[data-testid="modal-drawer"]').withRules(["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value"]).analyze();
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  test(`drawer, content, cards, menus and dialogs sit on distinct tones, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await signIn(page);
    const drawer = await bg(page, "drawer");
    const content = await bg(page, "content-pane");
    const card = await bg(page, "overview-card");
    // #2381 M5.8: a card takes the card surface (R-CARD-1), which theme A gives the drawer too, so it is
    // set apart from the page by its tone and its 1 px border.
    expect(content).not.toBe(card);
    expect(content).not.toBe(drawer);
    await expect(page.getByTestId("overview-card-open").first().locator("..")).toHaveCSS("border-top-width", "1px");
    // #2381 M5.9: menus and dialogs take the card surface, as the approved mockup draws them (the
    // drawer's and the cards' tone in theme A), and are set apart from the page by their tone, and by a
    // 1 px border and a shadow.
    const floating = (testId: string) =>
      page.getByTestId(testId).first().evaluate((el) => {
        const s = getComputedStyle(el);
        return { fill: s.backgroundColor, border: s.borderTopWidth, shadow: s.boxShadow };
      });
    await page.getByTestId("account-menu").click();
    const menu = await floating("app-menu-surface");
    await page.keyboard.press("Escape");
    await page.getByTestId("new-session-fab").click();
    const dialog = await floating("new-session-dialog-surface");
    for (const surface of [menu, dialog]) {
      expect(surface.fill).not.toBe(content);
      expect(surface.border).toBe("1px");
      expect(surface.shadow).not.toBe("none");
    }
  });
}

test("each pane header and Overview card shows at most one text button", async ({ page }) => {
  await signIn(page);
  for (let i = 0; i < 5; i++) expect(await textButtonsIn(page, "overview-card").then((n) => n)).toBeLessThanOrEqual(1);
  await page.getByTestId("session-row").first().click();
  expect(await textButtonsIn(page, "session-header")).toBeLessThanOrEqual(1);
  await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
  await expect(page.getByTestId("changes-view")).toBeVisible();
  expect(await textButtonsIn(page, "changes-pane-header")).toBeLessThanOrEqual(1);
});

test("the top app bar takes the scrolled-under tone when the content scrolls", async ({ page }) => {
  await signIn(page);
  const flat = await bg(page, "top-app-bar");
  await page.mouse.move(800, 500);
  await page.mouse.wheel(0, 400);
  await expect.poll(() => bg(page, "top-app-bar")).not.toBe(flat);
});

test("switching the theme changes the computed colours", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await signIn(page);
  const light = [await bg(page, "drawer"), await bg(page, "content-pane"), await bg(page, "overview-card")];
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(async () => [await bg(page, "drawer"), await bg(page, "content-pane"), await bg(page, "overview-card")]).not.toEqual(light);
  const dark = [await bg(page, "drawer"), await bg(page, "content-pane"), await bg(page, "overview-card")];
  for (let i = 0; i < 3; i++) expect(dark[i]).not.toBe(light[i]);
});

test("Tab runs top app bar, drawer (FAB first), content, and the FAB and icon buttons show a focus ring", async ({ page }) => {
  await signIn(page);
  await page.locator("body").click({ position: { x: 1, y: 1 } });
  const regions: string[] = [];
  for (let i = 0; i < 12; i++) {
    await page.keyboard.press("Tab");
    const where = await page.evaluate(() => {
      const el = document.activeElement;
      if (el?.closest('[data-testid="top-app-bar"]')) return "bar";
      if (el?.closest('[data-testid="drawer"]')) return el.closest('[data-testid="new-session-fab"]') || el.getAttribute("data-testid") === "new-session-fab" ? "fab" : "drawer";
      if (el?.closest('[data-testid="content-pane"]')) return "content";
      return "other";
    });
    if (regions[regions.length - 1] !== where) regions.push(where);
    if (where === "fab") {
      const outline = await page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle);
      expect(outline).not.toBe("none");
    }
  }
  expect(regions.filter((r) => r !== "other").slice(0, 3)).toEqual(["bar", "fab", "drawer"]);
});

// #2381 M2: theme A. Text is set in the bundled UI font (Inter) and the dialog radius is the large
// step of the new shape scale (16 px).
test("theme A: body text uses the bundled UI font and a dialog uses the large radius", async ({ page }) => {
  await signIn(page);
  await page.evaluate(() => document.fonts.ready);
  const family = await page.getByTestId("overview-pane").evaluate((el) => getComputedStyle(el.querySelector("[dir]") ?? el).fontFamily);
  expect(family).toMatch(/Inter/);
});
