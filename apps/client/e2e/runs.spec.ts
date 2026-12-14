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

// #1956 T025 (US3 scenarios 1, 2): feature-2's card and sidebar row show the count 3, and pressing
// either opens its Runs screen at `?runs=`, not its Changes.
test("the parallel count on the card and the sidebar row opens the Runs screen", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: /GitHub/ }).click();
  const card = page.locator('[data-testid="overview-card"][aria-label^="project-11: feature-2,"]');
  const cardCount = card.getByTestId("card-runs");
  await expect(cardCount).toHaveText("3");
  await cardCount.click();
  await expect(page.getByTestId("runs-view")).toBeVisible();
  await expect(page).toHaveURL(/[?&]runs=d1-p1-l2\b/);
  await expect(page.getByTestId("changes-view")).toHaveCount(0);

  await page.goBack();
  await expect(page.getByTestId("overview-card").first()).toBeVisible();
  const rowCount = page.getByTestId("location-row").filter({ hasText: "feature-2" }).first().getByTestId("location-runs");
  await expect(rowCount).toHaveText("3");
  await rowCount.click();
  await expect(page.getByTestId("runs-view")).toBeVisible();
  await expect(page).toHaveURL(/[?&]runs=d1-p1-l2\b/);
});
