// Navigation (#2061 T091, FR-040): the browser's Back and Forward move between opened sessions and
// the Overview, a session reached that way leaves keyboard focus with the app (not the terminal), and
// Alt+ArrowDown moves to the next session in sidebar order.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

const title = (page: Page) => page.getByTestId("session-title");
const focusInTerminal = (page: Page) => page.evaluate(() => !!document.activeElement?.closest(".xterm"));

test("Back and Forward reopen the sessions opened before, without focusing the terminal", async ({ page }) => {
  await signIn(page);
  const rows = page.getByTestId("session-row");
  await rows.nth(0).click();
  const first = (await title(page).textContent()) ?? "";
  await rows.nth(1).click();
  // Wait for the second session: reading the title at once can still see the first.
  await expect(title(page)).not.toHaveText(first);
  const second = (await title(page).textContent()) ?? "";
  await expect(page).toHaveURL(/\?session=/);

  await page.goBack();
  await expect(title(page)).toHaveText(first);
  expect(await focusInTerminal(page)).toBe(false);
  await page.goForward();
  await expect(title(page)).toHaveText(second);
  expect(await focusInTerminal(page)).toBe(false);
  await page.goBack();
  await page.goBack();
  await expect(page.getByTestId("overview-card").first()).toBeVisible();
});

test("Alt+ArrowDown opens the next session; the header shows its place and the sidebar the status", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").nth(0).click();
  const first = (await title(page).textContent()) ?? "";
  // Clicking the row gave the terminal the keyboard; xterm leaves Alt+Down to the page.
  await page.keyboard.press("Alt+ArrowDown");
  await expect(title(page)).not.toHaveText(first);
  await expect(page.getByTestId("breadcrumb-project")).toHaveText(/^project-\d+$/);
  await expect(page.getByTestId("breadcrumb-worktree")).toHaveText("default worktree");
  await expect(page.getByTestId("desk-status-daemons")).toHaveText(/^\d+ of \d+$/);
});

test("a copied session address opens that session, through sign-in", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").nth(2).click();
  const name = (await title(page).textContent()) ?? "";
  const address = page.url();
  await page.goto(address);
  await expect(page).toHaveURL(/sign-in\?returnTo=/);
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(title(page)).toHaveText(name);
});
