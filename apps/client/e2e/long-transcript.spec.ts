// #2249: OPENING a session that already has a long history draws only its newest entries; older
// ones are one press of "Show earlier entries" away. The mock seeds 1500 entries before the open.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

test("a session with a long history opens on its newest entries only", async ({ page }) => {
  await signIn(page);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { seedLongTranscript(session: string): void } }).__micoldMock.seedLongTranscript("d1-p1-l1-s1"));
  await page.getByTestId("session-row").first().click();
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll).toContainText("Echo: long history");
  const entries = page.getByTestId("transcript-entry");
  expect(await entries.count()).toBeLessThanOrEqual(200);
  await expect(scroll).not.toContainText("Start the long job");
  // Every tool card of a long history is folded (#2381 M5.3).
  await expect(page.getByTestId("transcript-entry").locator('[aria-expanded="true"]')).toHaveCount(0);
  const earlier = page.getByRole("button", { name: /^Show earlier entries/ });
  await expect(earlier).toBeVisible();
  const before = await entries.count();
  await earlier.click();
  await expect.poll(() => entries.count()).toBeGreaterThan(before);
  expect(await entries.count()).toBeLessThanOrEqual(400);
});
