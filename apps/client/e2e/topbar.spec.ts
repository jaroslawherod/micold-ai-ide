// 2174 T061 (US5, FR-007, FR-008, FR-014, SC-007): the top app bar and the sign-in card in a real
// browser. Neither shows a language picker; the bar holds its five items and its account menu signs
// out; the sign-in card is centred and at most 400 px wide; a Polish browser gets a Polish sign-in.
import { expect, test } from "@playwright/test";
import { openSettings, signIn, startInLocale } from "./helpers";

test("neither the sign-in page nor the top app bar shows a language picker", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("sign-in-card")).toBeVisible();
  await expect(page.getByRole("radiogroup")).toHaveCount(0);
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("top-app-bar")).toBeVisible();
  await expect(page.getByRole("radiogroup")).toHaveCount(0);
});

test("the top app bar holds the navigation icon, the Micold home link, Go to, Settings and the account menu", async ({ page }) => {
  await signIn(page);
  const bar = page.getByTestId("top-app-bar");
  const ids = await bar.locator("[data-testid]").evaluateAll((els) => els.map((e) => e.getAttribute("data-testid")));
  const order = ["nav-toggle", "home-link", "quick-switcher-open", "settings-open", "account-menu"].map((id) => ids.indexOf(id));
  expect(order.every((i) => i >= 0)).toBe(true);
  expect([...order].sort((a, b) => a - b)).toEqual(order);
  await expect(bar.getByRole("link", { name: "Micold home" })).toBeVisible();
  await expect(page.getByTestId("quick-switcher-open")).toHaveText(/Go to… (Ctrl|Cmd)\+K/);
  await page.getByTestId("quick-switcher-open").click();
  await expect(page.getByTestId("quick-switcher")).toBeVisible();
});

test("the account menu signs out and lands on sign-in; Escape closes it and returns to its button", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("account-menu").click();
  await expect(page.getByTestId("sign-out")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("sign-out")).toHaveCount(0);
  await expect(page.getByTestId("account-menu")).toBeFocused();
  await page.getByTestId("account-menu").click();
  await page.getByTestId("sign-out").click();
  await expect(page.getByTestId("sign-in-card")).toBeVisible();
  await expect(page).toHaveURL(/\/sign-in/);
});

test("the navigation icon hides and shows the sidebar, and the choice survives a reload", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("sidebar-pane")).toHaveCount(0);
  await page.reload();
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
  await expect(page.getByTestId("sidebar-pane")).toHaveCount(0);
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("sidebar")).toBeVisible();
});

for (const width of [390, 1280]) {
  test(`the sign-in card is centred and at most 400 px wide at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/");
    const card = (await page.getByTestId("sign-in-card").boundingBox())!;
    expect(card.width).toBeLessThanOrEqual(400.5);
    expect(Math.abs(card.x + card.width / 2 - width / 2)).toBeLessThanOrEqual(1);
    if (width < 400 + 32) expect(card.width).toBeGreaterThanOrEqual(width - 2 * 24);
  });
}

test.describe("a browser set to Polish", () => {
  test.use({ locale: "pl-PL" });
  test("shows the sign-in page in Polish when no language was chosen", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Zaloguj się do Micold" })).toBeVisible();
    await expect(page.locator("html")).toHaveAttribute("lang", "pl");
  });
});

// BUG-2231: the Micold mark and name are one link home, from every screen.
test.describe("the Micold home link (BUG-2231)", () => {
  test("leaves Settings for the Overview", async ({ page }) => {
    await signIn(page);
    await openSettings(page, "appearance");
    await page.getByTestId("home-link").click();
    await expect(page.getByTestId("overview-pane")).toBeVisible();
    expect(new URL(page.url()).pathname).toBe("/");
  });

  test("leaves an open session for the Overview", async ({ page }) => {
    await signIn(page);
    await page.getByTestId("session-row").nth(0).click();
    await expect(page).toHaveURL(/session=/);
    await page.getByTestId("home-link").click();
    await expect(page.getByTestId("overview-pane")).toBeVisible();
    await expect(page).not.toHaveURL(/session=/);
  });

  test("leaves the Changes view for the Overview", async ({ page }) => {
    await signIn(page);
    await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
    await expect(page.getByTestId("changes-view")).toBeVisible();
    await expect(page).toHaveURL(/changes=/);
    await page.getByTestId("home-link").click();
    await expect(page.getByTestId("overview-pane")).toBeVisible();
    await expect(page).not.toHaveURL(/changes=/);
  });

  test("leaves the bare Overview as it is", async ({ page }) => {
    await signIn(page);
    const before = page.url();
    await page.getByTestId("home-link").click();
    await expect(page.getByTestId("overview-pane")).toBeVisible();
    expect(page.url()).toBe(before);
  });

  test.describe("in Polish", () => {
    test.use({ locale: "pl-PL" });
    test("is named in Polish", async ({ page }) => {
      await startInLocale(page, "pl");
      await signIn(page);
      await expect(page.getByTestId("home-link")).toHaveAccessibleName("Micold, strona główna");
    });
  });
});
