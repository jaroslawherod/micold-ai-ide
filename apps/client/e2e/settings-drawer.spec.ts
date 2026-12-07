// #2232 US5 (FR-005): the Settings page shows the navigation drawer the home page has, beside the
// content from 600 px and as the modal drawer below, and a session picked in it opens on the home screen.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

test("Settings shows the navigation drawer at desktop width, and a session in it opens home", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(page.getByTestId("sidebar")).toBeVisible();
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("session-header")).toBeVisible();
  expect(new URL(page.url()).pathname).toBe("/");
  expect(new URL(page.url()).searchParams.get("session")).toBeTruthy();
});

test.describe("at 390 px", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("Settings has the navigation menu and the sections menu, and a session in the modal drawer opens home", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await signIn(page);
    await page.getByTestId("settings-open").click();
    await expect(page.getByTestId("settings-page")).toBeVisible();
    await expect(page.getByRole("button", { name: "Open navigation" })).toBeVisible();
    await page.getByTestId("settings-section-appearance").click();
    await expect(page.getByRole("button", { name: "Open the settings sections" })).toBeVisible();
    await page.getByTestId("nav-toggle").click();
    const drawer = page.getByTestId("modal-drawer");
    await expect(drawer).toBeVisible();
    await drawer.getByTestId("session-row").first().click();
    await expect(page.getByTestId("session-header")).toBeVisible();
    expect(new URL(page.url()).searchParams.get("session")).toBeTruthy();
  });
});
