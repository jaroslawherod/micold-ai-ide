// #2249: a transcript of thousands of entries draws only its newest page and opens fast; older
// entries are one press of "Show earlier entries" away. The mock's "long transcript" prompt adds 1500.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

test("a long transcript draws its newest entries only and shows older ones on request", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByLabel("Prompt", { exact: true }).fill("long transcript");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const scroll = page.getByTestId("transcript-scroll");
  const started = Date.now();
  await expect(scroll).toContainText("Echo: long transcript");
  // Time budget for the newest content to be drawn, however long the history.
  expect(Date.now() - started).toBeLessThan(5_000);
  const entries = page.getByTestId("transcript-entry");
  expect(await entries.count()).toBeLessThanOrEqual(200);
  const earlier = page.getByRole("button", { name: /^Show earlier entries/ });
  await expect(earlier).toBeVisible();
  const before = await entries.count();
  await earlier.click();
  await expect.poll(() => entries.count()).toBeGreaterThan(before);
  expect(await entries.count()).toBeLessThanOrEqual(400);
});
