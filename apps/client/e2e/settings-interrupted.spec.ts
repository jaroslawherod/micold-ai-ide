// #2126 M9 T071 (US7, FR-023): a task a daemon restart interrupted is listed under the daemon's
// tokens with a Restart button; pressing it sends the order again and the row goes. Mock build, in
// chromium, firefox and webkit.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

test("lists an interrupted task and restarts it", async ({ page }) => {
  await signIn(page);
  await page.evaluate(() =>
    (globalThis as unknown as { __micoldMock: { setInterruptedTasks(rows: unknown[]): void } }).__micoldMock.setInterruptedTasks([
      { daemon: "d1", task: "location:d1:p#w1", project: "d1:p", dir: "w1" },
    ]),
  );
  await openSettings(page, "tokens");
  const section = page.getByTestId("settings-interrupted-d1");
  await section.scrollIntoViewIfNeeded();
  await expect(section).toContainText("d1:p — w1");
  await section.getByRole("button", { name: "Restart" }).click();
  await expect(section).toContainText("start the sessions again");
  await expect(section.getByRole("button", { name: "Restart" })).toHaveCount(0);
});
