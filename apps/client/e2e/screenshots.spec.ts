// Screenshots for the visual pass (#1735, FR-021, SC-003, T057): the home route at 1280, 800 and
// 390 px in light and dark, in Chromium, to e2e/screenshots-out/ (gitignored;
// the committed e2e/screenshots/ are the recorded set of the visual pass). Also asserts the Overview's column
// count: one column below the sidebar under 600 px, the sidebar beside it from 600 px.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

// 2174 T061 (SC-007): the top app bar at 1440 x 900 is at most 48 px tall; the Settings page and the
// sign-in card are recorded beside the home route.
test("the top app bar is at most 48 px tall at 1440 x 900", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await expect(page.getByRole("button", { name: /GitHub/ })).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots-out/sign-in-1440.png" });
  await page.getByRole("button", { name: /GitHub/ }).click();
  const bar = (await page.getByTestId("top-app-bar").boundingBox())!;
  expect(bar.height).toBeLessThanOrEqual(48);
  expect(bar.width).toBeGreaterThanOrEqual(1440 - 1);
  await page.getByTestId("settings-open").click();
  await page.getByTestId("settings-section-appearance").click();
  await expect(page.getByTestId("theme-choice")).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots-out/settings-1440.png" });
});

for (const scheme of ["light", "dark"] as const) {
  for (const width of [1280, 800, 390]) {
    test(`home at ${width} px, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width, height: 900 });
      await signIn(page);
      const columns = await page.getByTestId("overview-card").evaluateAll((cards) => new Set(cards.map((c) => Math.round(c.getBoundingClientRect().left))).size);
      const sidebar = (await page.getByTestId("sidebar-pane").boundingBox())!;
      const overview = (await page.getByTestId("overview-pane").boundingBox())!;
      if (width < 600) {
        expect(columns).toBe(1);
        expect(overview.y).toBeGreaterThanOrEqual(sidebar.y + sidebar.height - 1);
      } else {
        expect(overview.x).toBeGreaterThanOrEqual(sidebar.x + sidebar.width - 1);
      }
      // 2174 SC-007: the top app bar is at most 48 px tall.
      const bar = (await page.getByTestId("top-app-bar").boundingBox())!;
      expect(bar.height).toBeLessThanOrEqual(48);
      await page.screenshot({ path: `e2e/screenshots-out/home-${width}-${scheme}.png` });
      if (width < 600) {
        // The Overview sits under the sidebar in the one scroll view: show where it starts.
        await page.getByTestId("overview-pane").evaluate((el) => el.scrollIntoView());
        await page.screenshot({ path: `e2e/screenshots-out/home-${width}-${scheme}-overview.png` });
      }
    });
  }
}
