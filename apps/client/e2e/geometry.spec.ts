// Layout parity on all three engines (#2381 M4): what the pixel diff cannot cover across browsers.
// Structure only, no pixels: the regions exist, nothing overflows the page horizontally, long tree
// names do not widen the sidebar. Assertions for L1 regions that M5 has not built yet are added by the
// M5 PR that builds them. Uses the screens of e2e/visual/screens.ts.
import { expect, test } from "@playwright/test";
import { openScreen, screens, variants } from "./visual/screens";

const keyScreens = screens.filter((s) => ["overview", "session-transcript", "changes-worktree", "settings-appearance"].includes(s.name));

for (const v of variants) {
  test.describe(`geometry ${v.label}`, () => {
    test.use({ viewport: { width: v.width, height: v.height }, colorScheme: v.scheme, reducedMotion: "reduce" });
    for (const screen of keyScreens) {
      test(`${screen.name} has no horizontal page overflow`, async ({ page }) => {
        await openScreen(page, screen, v.width < 600);
        const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        expect(overflow).toBeLessThanOrEqual(0);
      });
    }
  });
}

test.describe("regions at 1280", () => {
  test.use({ viewport: { width: 1280, height: 800 }, reducedMotion: "reduce" });
  test("the top bar spans the width and the sidebar stays a narrow column", async ({ page }) => {
    await openScreen(page, screens.find((s) => s.name === "overview")!, false);
    const bar = (await page.getByTestId("top-app-bar").boundingBox())!;
    expect(bar.width).toBeGreaterThanOrEqual(1279);
    const drawer = (await page.getByTestId("drawer").boundingBox())!;
    expect(drawer.width).toBeGreaterThan(150);
    expect(drawer.width).toBeLessThan(480);
  });
});
