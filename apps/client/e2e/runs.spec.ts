// #1956 T015 (US1): `?runs=<location>` on the mock fixture shows both groups and the error row.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

test("the Runs screen shows the running and the not-running group, error marked", async ({ page }) => {
  await signIn(page);
  await page.goto("/?runs=d1-p1-l2");
  const github = page.getByRole("button", { name: /GitHub/ });
  if (await github.isVisible().catch(() => false)) await github.click();
  await expect(page.getByTestId("runs-view")).toBeVisible();
  await expect(page.getByTestId("runs-scope")).toBeVisible();
  await expect(page.getByTestId("runs-group-running").getByTestId("run-row")).toHaveCount(3);
  await expect(page.getByTestId("runs-group-notRunning").getByTestId("run-row")).toHaveCount(3);
  await expect(page.getByTestId("runs-group-notRunning").getByTestId("state-text").first()).toHaveText("Error");
});
