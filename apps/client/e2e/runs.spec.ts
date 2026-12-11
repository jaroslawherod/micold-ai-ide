// #1956 T015 (US1): `?runs=<location>` on the mock fixture shows both groups and the error row.
import { expect, test } from "@playwright/test";

test("the Runs screen shows the running and the not-running group, error marked", async ({ page }) => {
  // Open the address first and sign in on it, as worktree-session.spec.ts does for ?session=: after a
  // reload the sign-in screen comes back, and a non-waiting `isVisible()` check missed it.
  await page.goto("/?runs=d1-p1-l2");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("runs-view")).toBeVisible();
  await expect(page.getByTestId("runs-scope")).toBeVisible();
  await expect(page.getByTestId("runs-group-running").getByTestId("run-row")).toHaveCount(3);
  await expect(page.getByTestId("runs-group-notRunning").getByTestId("run-row")).toHaveCount(3);
  await expect(page.getByTestId("runs-group-notRunning").getByTestId("state-text").first()).toHaveText("Error");
});
