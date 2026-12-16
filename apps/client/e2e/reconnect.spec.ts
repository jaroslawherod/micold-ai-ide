// #1742 T040 (US3, FR-007): the orchestrator says `going_away` and closes 1012; the client redials at
// once and the connection banner never appears (a rollout is not an error). Mock build, in chromium,
// firefox and webkit; the real wire (`going_away` frame, close 1012, jittered redial) is covered by
// packages/protocol/tests/connection.test.ts and real/RealOrchestratorApi.test.ts.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

test("a going_away notice reconnects with no error banner", async ({ page }) => {
  await signIn(page);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { goingAway(): void } }).__micoldMock.goingAway());
  // Through the redial and after it: no banner, and the app is still the signed-in overview.
  await expect(page.getByTestId("connection-banner")).toHaveCount(0);
  await page.waitForTimeout(600);
  await expect(page.getByTestId("connection-banner")).toHaveCount(0);
  await expect(page.getByTestId("overview-pane")).toBeVisible();
});
