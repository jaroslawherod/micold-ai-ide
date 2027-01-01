// Scrollbars follow the theme (#3525).
import { expect, test } from "@playwright/test";
import { openSeeded, signIn } from "./helpers";

for (const colorScheme of ["dark", "light"] as const) {
  test(`a scroll area's scrollbar takes the ${colorScheme} theme`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await signIn(page);
    await openSeeded(page, "seedLongTranscript");
    const styles = await page.evaluate(() => {
      const scrollers = Array.from(document.querySelectorAll("*")).filter((n) => /auto|scroll/.test(getComputedStyle(n).overflowY));
      return scrollers.map((n) => `${getComputedStyle(n).colorScheme} ${getComputedStyle(n).scrollbarColor}`);
    });
    expect(styles.length).toBeGreaterThan(0);
    // The theme's outline colour on no track: never the browser's own (`auto`).
    for (const style of styles) expect(style).toMatch(new RegExp(`^${colorScheme} rgb\\(\\d+, \\d+, \\d+\\) rgba\\(0, 0, 0, 0\\)$`));
  });
}
