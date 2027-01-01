// #2208: in a structured session's composer Enter sends, and Alt+Enter or Shift+Enter add a new line at
// the caret. An empty draft is never sent. The mock's first session of a location is an agent session.
import { expect, test, type Locator, type Page } from "@playwright/test";
import { signIn } from "./helpers";

async function openComposer(page: Page): Promise<{ box: Locator; scroll: Locator }> {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const box = page.getByLabel("Prompt", { exact: true });
  await expect(box).toBeVisible();
  return { box, scroll: page.getByTestId("transcript-scroll") };
}

test("Enter sends the prompt and clears the box", async ({ page }) => {
  const { box, scroll } = await openComposer(page);
  await box.fill("enter sends this");
  await box.press("Enter");
  await expect(box).toHaveValue("");
  await expect(scroll).toContainText("enter sends this");
});

test("Ctrl+Enter still sends", async ({ page }) => {
  const { box, scroll } = await openComposer(page);
  await box.fill("ctrl enter sends this");
  await box.press("Control+Enter");
  await expect(box).toHaveValue("");
  await expect(scroll).toContainText("ctrl enter sends this");
});

test("Alt+Enter adds a new line at the caret and does not send", async ({ page }) => {
  const { box, scroll } = await openComposer(page);
  await box.click();
  await page.keyboard.type("ac");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Alt+Enter");
  await page.keyboard.type("b");
  await expect(box).toHaveValue("a\nbc");
  await page.keyboard.press("Alt+Enter");
  await expect(box).toHaveValue("a\nb\nc");
  await expect(scroll).not.toContainText("bc");
});

test("Shift+Enter adds a new line and does not send", async ({ page }) => {
  const { box, scroll } = await openComposer(page);
  await box.click();
  await page.keyboard.type("one");
  await page.keyboard.press("Shift+Enter");
  await page.keyboard.type("two");
  await expect(box).toHaveValue("one\ntwo");
  await expect(scroll).not.toContainText("two");
});

test("Enter on an empty or blank draft sends nothing", async ({ page }) => {
  const { box, scroll } = await openComposer(page);
  // The history loads after the box is there: a baseline read before it is the loading note (#3407).
  await expect(scroll).toContainText("Hello. What shall we do?");
  const before = await scroll.innerText();
  await box.press("Enter");
  await box.fill("   ");
  await box.press("Enter");
  await expect(box).toHaveValue(/^\s*$/);
  await expect(page.getByTestId("composer-send")).toBeDisabled();
  expect(await scroll.innerText()).toBe(before);
});

test("the hint names Enter and Alt+Enter", async ({ page }) => {
  await openComposer(page);
  await page.getByLabel("Prompt", { exact: true }).focus();
  await expect(page.getByTestId("composer-hint")).toHaveText(/^Enter to send, (Alt|Option)\+Enter for a new line$/);
});
