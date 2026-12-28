// 2174 T067 (US4, FR-013-FR-017, SC-008): Settings is a page with its own address that the browser's
// Back leaves; Polski and Dark apply at once and survive a reload; System follows the browser's scheme
// live. It has no section for the daemons, and the address of the one it had opens its first (#3074).
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

/** The page's background colour, as the theme set it. */
const background = (page: import("@playwright/test").Page) =>
  page.getByTestId("settings-page").evaluate((el) => {
    for (let n: Element | null = el; n; n = n.parentElement) {
      const c = getComputedStyle(n).backgroundColor;
      if (c !== "rgba(0, 0, 0, 0)" && c !== "transparent") return c;
    }
    return "";
  });

const luminance = (rgb: string) => {
  const [r, g, b] = (rgb.match(/\d+/g) ?? ["0", "0", "0"]).map(Number);
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
};

test("Settings has its own address, its sections, and Back returns to where the user was", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await expect(page).toHaveURL(/session=/);
  const before = page.url();
  await page.getByTestId("settings-open").click();
  await expect(page).toHaveURL(/\/settings/);
  for (const id of ["account", "appearance", "projects", "integrations", "tokens"]) await expect(page.getByTestId(`settings-section-${id}`)).toBeVisible();
  await page.getByTestId("settings-section-integrations").click();
  await expect(page).toHaveURL(/section=integrations/);
  await page.goBack();
  await expect(page).toHaveURL(before);
  await expect(page.getByTestId("session-content")).toBeVisible();
});

test("a section's address opens it after sign-in", async ({ page }) => {
  await page.goto("/settings?section=tokens");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("settings-body-tokens")).toBeVisible();
  await expect(page.getByTestId("settings-section-tokens")).toHaveAttribute("aria-current", "location");
});

for (const [size, width, height] of [["wide", 1280, 800], ["narrow", 390, 844]] as const) {
  test(`the address of the Daemons section that is gone opens Account (${size})`, async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.setViewportSize({ width, height });
    await page.goto("/settings?section=daemons");
    await page.getByRole("button", { name: /GitHub/ }).click();
    await expect(page.getByTestId("settings-body-account")).toBeInViewport();
    await expect(page.getByTestId("settings-section-account")).toHaveAttribute("aria-current", "location");
    await expect(page.getByTestId("settings-section-daemons")).toHaveCount(0);
    await expect(page.getByTestId("settings-body-daemons")).toHaveCount(0);
    await expect(page.getByRole("switch", { name: /Worktree guard|Save terminal history/ })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^(Add provisioned daemon|Create token|Reconnect|Forget|Revoke.*)$/ })).toHaveCount(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
    expect(errors).toEqual([]);
  });
}

test("Polski and Dark apply at once and survive a reload", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await signIn(page);
  await openSettings(page, "appearance");
  const light = await background(page);
  await page.getByRole("radio", { name: "Polski" }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "pl");
  await expect(page.getByTestId("settings-section-appearance")).toHaveText("Wygląd");
  await page.getByTestId("theme-choice").getByRole("radio", { name: "Ciemny" }).click();
  await expect.poll(() => background(page)).not.toBe(light);
  expect(luminance(await background(page))).toBeLessThan(luminance(light));
  await page.reload();
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "pl");
  await expect(page.getByTestId("theme-choice").getByRole("radio", { name: "Ciemny" })).toBeChecked();
  expect(luminance(await background(page))).toBeLessThan(luminance(light));
});

test("System follows the browser's scheme live", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await signIn(page);
  await openSettings(page, "appearance");
  await expect(page.getByTestId("theme-choice").getByRole("radio", { name: "System" })).toBeChecked();
  const light = await background(page);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(async () => luminance(await background(page))).toBeLessThan(luminance(light));
  await page.getByTestId("theme-choice").getByRole("radio", { name: "Light" }).click();
  await expect.poll(() => background(page)).toBe(light);
});
