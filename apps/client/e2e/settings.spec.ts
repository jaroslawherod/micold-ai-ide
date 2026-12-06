// 2174 T067 (US4, FR-013-FR-017, SC-008): Settings is a page with its own address that the browser's
// Back leaves; Polski and Dark apply at once and survive a reload; System follows the browser's scheme
// live; a last-seen time is relative with the full time on hover.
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
  for (const id of ["account", "appearance", "daemons", "integrations", "tokens"]) await expect(page.getByTestId(`settings-section-${id}`)).toBeVisible();
  await page.getByTestId("settings-section-daemons").click();
  await expect(page).toHaveURL(/section=daemons/);
  await page.goBack();
  await expect(page).toHaveURL(before);
  await expect(page.getByTestId("session-content")).toBeVisible();
});

test("a section's address opens it after sign-in", async ({ page }) => {
  await page.goto("/settings?section=tokens");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("settings-body-tokens")).toBeVisible();
  await expect(page.getByTestId("settings-section-tokens")).toHaveAttribute("aria-selected", "true");
});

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

test("a daemon's last-seen time is relative, with the full date and time on hover", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "daemons");
  const seen = page.getByTestId("daemon-last-seen-d1");
  await expect(seen).toHaveText(/ago$/);
  await seen.hover();
  await expect(page.getByTestId("tooltip")).toHaveText(/\d{4}/);
  await page.mouse.move(0, 0);
  await expect(page.getByTestId("tooltip")).toHaveCount(0);
  await seen.focus();
  await expect(page.getByTestId("tooltip")).toBeVisible();
});

test("below 600 px the sections are a level of their own", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await signIn(page);
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-section-account")).toBeVisible();
  await expect(page.getByTestId("settings-content")).toHaveCount(0);
  await page.getByTestId("settings-section-appearance").click();
  await expect(page.getByTestId("settings-section-account")).toHaveCount(0);
  await expect(page.getByTestId("theme-choice")).toBeVisible();
  await page.getByTestId("settings-back").click();
  await expect(page.getByTestId("settings-section-account")).toBeVisible();
});

test("after the browser's Back to the list, a wide pick then the narrow Back stays in Settings", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await signIn(page);
  await page.getByTestId("settings-open").click();
  await page.getByTestId("settings-section-appearance").click();
  await expect(page).toHaveURL(/section=appearance/);
  await page.goBack();
  await expect(page.getByTestId("settings-section-account")).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByTestId("settings-section-daemons").click();
  await expect(page).toHaveURL(/section=daemons/);
  await page.setViewportSize({ width: 390, height: 800 });
  await page.getByTestId("settings-back").click();
  await expect(page).toHaveURL(/\/settings$/);
  await expect(page.getByTestId("settings-section-account")).toBeVisible();
});
