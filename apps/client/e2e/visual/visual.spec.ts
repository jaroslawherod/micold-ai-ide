// Visual regression (#2381 M4): every screen of screens.ts in four variants (light and dark, 1280 and
// 390 wide) compared pixel by pixel with baselines that CI or a developer captures from the merge base.
// Baselines are never committed (e2e/visual-baseline/ is git-ignored). Chromium only: cross-engine pixel
// diffs flake on font rasterisation; geometry.spec.ts covers layout parity on all three engines.
// Run: `mise run client-visual`. First run (or after an intended look change): `--update-snapshots`
// on the base, then run again on the change; see docs/development/ui-design-rules.md.
import { expect, test } from "@playwright/test";
import { openScreen, screens, variants } from "./screens";

for (const v of variants) {
  test.describe(v.label, () => {
    test.use({ viewport: { width: v.width, height: v.height }, colorScheme: v.scheme, reducedMotion: "reduce" });
    for (const screen of screens) {
      test(screen.name, async ({ page }) => {
        // A fixed clock keeps relative times ("5 min ago") identical between the base and the change.
        await page.clock.install({ time: new Date("2026-01-15T12:00:00Z") });
        await openScreen(page, screen, v.width < 600);
        await expect(page).toHaveScreenshot(`${screen.name}.${v.label}.png`, { animations: "disabled", caret: "hide", maxDiffPixelRatio: 0.001 });
      });
    }
  });
}
