// #2989 FR-023: the coordinator desk, against the mock. `?mock-coordinators=` seeds running coordinators
// (`coord-1`, ...) that a reload finds again; the mock's sign-in is in memory, so a reload signs in again.
import { expect, test, type Page } from "@playwright/test";
import { signInToDesk } from "./helpers";

const github = (page: Page) => page.getByRole("button", { name: /GitHub/ }).click();
const TWO = "/?mock-coordinators=alpha,beta";

test.describe("wide", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("the main address opens the last coordinator with a usable composer, and a reload keeps this window's", async ({ page, context }) => {
    await signInToDesk(page, TWO);
    await expect(page).toHaveURL(/\/coordinator\?.*id=coord-1/);
    await expect(page.getByLabel("Prompt")).toBeEditable();
    await page.getByTestId("coordinator-row-beta").click();
    await expect(page.getByTestId("desk-header")).toContainText("beta");

    const other = await context.newPage();
    await signInToDesk(other, TWO);
    await expect(other).toHaveURL(/id=coord-2/);
    await other.getByTestId("coordinator-row-alpha").click();
    await expect(other.getByTestId("desk-header")).toContainText("alpha");

    await page.reload();
    await github(page);
    await expect(page.getByTestId("desk-header")).toContainText("beta");
  });

  test("an unknown id opens the first coordinator", async ({ page }) => {
    await signInToDesk(page, "/coordinator?mock-coordinators=alpha,beta&id=gone");
    await expect(page).toHaveURL(/id=coord-1/);
    await expect(page.getByTestId("desk-header")).toContainText("alpha");
  });

  test("a coordinator created here is selected", async ({ page }) => {
    await signInToDesk(page, TWO);
    await page.getByTestId("new-coordinator-action").click();
    const dialog = page.getByTestId("new-coordinator-dialog");
    await dialog.getByRole("textbox").first().fill("gamma");
    await dialog.getByRole("checkbox").first().click();
    await dialog.getByTestId("new-coordinator-submit").click();
    await expect(page.getByTestId("desk-header")).toContainText("gamma");
    await expect(page.getByTestId("coordinator-row-gamma")).toBeVisible();
  });

  test("with browser storage blocked the first coordinator opens", async ({ page }) => {
    await page.addInitScript(() => {
      for (const name of ["localStorage", "sessionStorage"])
        Object.defineProperty(window, name, {
          get() {
            throw new DOMException("blocked", "SecurityError");
          },
        });
    });
    await signInToDesk(page, TWO);
    await expect(page.getByTestId("desk-header")).toContainText("alpha");
  });

  test("the keyboard shortcuts work on the desk", async ({ page }) => {
    await signInToDesk(page, TWO);
    await page.getByTestId("coordinator-row-alpha").focus();
    await page.keyboard.press("ControlOrMeta+KeyK");
    await expect(page.getByTestId("quick-switcher")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("quick-switcher")).toHaveCount(0);
    await page.getByTestId("coordinator-row-alpha").focus();
    await page.keyboard.press("?");
    await expect(page.getByTestId("shortcut-sheet")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("shortcut-sheet")).toHaveCount(0);
    await page.keyboard.press("Alt+KeyN");
    await expect(page.getByTestId("new-session-dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
    await page.keyboard.press("Alt+ArrowDown");
    await expect(page).toHaveURL(/\/sessions\?session=/);
  });
});
