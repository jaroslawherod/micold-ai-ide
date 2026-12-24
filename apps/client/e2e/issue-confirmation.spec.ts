// #2816 (FR-007): what a coordinator is about to write to GitHub is all in the dialog, on a wide and
// on a small window, and however long it is, the answer buttons stay on screen.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

const BODY = ["It sticks on **rainy** days.", ...Array.from({ length: 60 }, (_, i) => `${i + 1}. another line about the door`), "The last line."].join("\n");

for (const [name, size] of [["wide", { width: 1280, height: 800 }], ["phone", { width: 390, height: 664 }]] as const) {
  test(`the issue dialog shows the whole text (${name})`, async ({ page }) => {
    await page.setViewportSize(size);
    await signIn(page);
    await page.evaluate((body) => {
      (globalThis as unknown as { __micoldMock: { requestConfirmation(c: unknown): number } }).__micoldMock.requestConfirmation({
        daemon: "d1",
        operation: "comment_on_issue",
        target: "octo/app",
        requester: "Planner",
        issue: { repository: "octo/app", number: 41, title: "Broken door", body },
      });
    }, BODY);
    const dialog = page.getByTestId("confirmation-dialog");
    await expect(dialog.getByText("Planner wants to comment on issue #41 in octo/app.")).toBeVisible();
    await expect(dialog.getByText("Broken door")).toBeVisible();
    await expect(dialog.getByText("Confirming also covers every issue and comment this session later writes to octo/app.")).toBeInViewport();
    const text = page.getByTestId("confirmation-issue-body");
    await expect(text).toHaveText(BODY);
    for (const button of ["Deny", "Confirm"]) await expect(dialog.getByRole("button", { name: button })).toBeInViewport({ ratio: 1 });
    await page.screenshot({ path: test.info().outputPath("dialog.png") });

    // The end of the text is reached by scrolling, and the buttons do not move away.
    await text.evaluate((e) => {
      let box = e.parentElement;
      while (box && box.scrollHeight <= box.clientHeight + 1) box = box.parentElement;
      box!.scrollTop = box!.scrollHeight;
    });
    const end = await text.boundingBox();
    const confirm = await dialog.getByRole("button", { name: "Confirm" }).boundingBox();
    expect(end!.y + end!.height).toBeLessThanOrEqual(confirm!.y + 1);
    await dialog.getByRole("button", { name: "Confirm" }).click();
    await expect(dialog).toHaveCount(0);
  });
}
