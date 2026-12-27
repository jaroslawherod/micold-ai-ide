// #2816 (FR-007): what a coordinator is about to write to GitHub is all in the dialog, on a wide and
// on a small window, and however long it is, the answer buttons stay on screen.
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { createCoordinator, openAllSessions, provisionMock, signIn, signInToDesk } from "./helpers";

const DELETE = { daemon: "d1", operation: "delete_session", target: "old", requester: "Planner" };

/** A coordinator's request arrives, as the orchestrator sends it. */
async function request(page: Page, confirmation: Record<string, unknown>): Promise<void> {
  await page.evaluate((c) => (globalThis as unknown as { __micoldMock: { requestConfirmation(c: unknown): number } }).__micoldMock.requestConfirmation(c), confirmation);
}

/** From "All sessions": a coordinator's desk with "All sessions" right before it in the browser's history. */
async function openDesk(page: Page): Promise<void> {
  await page.getByTestId("coordinators-destination").click();
  await createCoordinator(page, "Planner");
  await openAllSessions(page);
  await page.getByTestId("coordinators-destination").click();
  await expect(page.getByTestId("coordinator-name")).toBeVisible();
}

const answers = (page: Page) => page.evaluate(() => (globalThis as unknown as { __micoldMock: { confirmationAnswers(): unknown } }).__micoldMock.confirmationAnswers());

const BODY = ["It sticks on **rainy** days.", ...Array.from({ length: 60 }, (_, i) => `${i + 1}. another line about the door`), "The last line."].join("\n");

for (const [name, size] of [["wide", { width: 1280, height: 800 }], ["phone", { width: 390, height: 664 }]] as const) {
  test(`the issue dialog shows the whole text (${name})`, async ({ page }) => {
    await page.setViewportSize(size);
    await signIn(page);
    await request(page, {
      daemon: "d1",
      operation: "comment_on_issue",
      target: "octo/app",
      requester: "Planner",
      issue: { repository: "octo/app", number: 41, title: "Broken door", body: BODY },
    });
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

// The request shows on whichever page is open (FR-007, US4.3), not on the overview only.
for (const where of ["overview", "desk", "Settings"] as const) {
  test(`a request that comes on the ${where} shows its dialog there, once, and the answer counts`, async ({ page }) => {
    await signIn(page);
    if (where === "desk") await openDesk(page);
    if (where === "Settings") {
      await page.getByTestId("settings-open").click();
      await expect(page.getByTestId("settings-page")).toBeVisible();
    }
    await request(page, DELETE);
    const dialog = page.getByTestId("confirmation-dialog");
    await expect(dialog).toHaveCount(1);
    await expect(dialog.getByText("Planner wants to delete the session “old”.")).toBeVisible();
    await page.screenshot({ path: test.info().outputPath("dialog.png") });
    await dialog.getByRole("button", { name: "Confirm" }).click();
    await expect(dialog).toHaveCount(0);
    expect(await answers(page)).toEqual([{ id: 1, allow: true }]);
  });
}

// The dialog covers the page, so the user moves by the browser's history.
for (const [where, pageId] of [["desk", "coordinator-name"], ["Settings", "settings-page"]] as const) {
  test(`a request open on the ${where} stays on screen, once, while the user goes to the overview and back`, async ({ page }) => {
    await signIn(page);
    if (where === "desk") await openDesk(page);
    else await page.getByTestId("settings-open").click();
    await expect(page.getByTestId(pageId)).toBeVisible();
    await request(page, DELETE);
    const dialog = page.getByTestId("confirmation-dialog");
    await expect(dialog).toHaveCount(1);
    for (const shown of ["overview-pane", pageId, "overview-pane"]) {
      if (shown === pageId) await page.goForward();
      else await page.goBack();
      await expect(page.getByTestId(shown)).toBeVisible();
      await expect(dialog).toHaveCount(1);
      await expect(dialog).toBeVisible();
    }
    await dialog.getByRole("button", { name: "Deny" }).click();
    await expect(dialog).toHaveCount(0);
    expect(await answers(page)).toEqual([{ id: 1, allow: false }]);
  });
}

test("a viewer is asked on no page", async ({ page }) => {
  await signIn(page);
  await openDesk(page);
  await provisionMock(page, "setRole", "viewer");
  await request(page, DELETE);
  const dialog = page.getByTestId("confirmation-dialog");
  await expect(dialog).toHaveCount(0);
  await page.goBack();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
  await expect(dialog).toHaveCount(0);
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(dialog).toHaveCount(0);
});

// A request that arrives over another dialog leaves what the user typed there alone.
test("a dialog of another kind keeps what was typed in it", async ({ page }) => {
  await signInToDesk(page);
  await page.getByTestId("new-coordinator-action").click();
  const other = page.getByTestId("new-coordinator-dialog");
  const name = other.getByRole("textbox").first();
  await name.fill("Half typed");
  await request(page, DELETE);
  const dialog = page.getByTestId("confirmation-dialog");
  await dialog.getByRole("button", { name: "Deny" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(name).toHaveValue("Half typed");
});
