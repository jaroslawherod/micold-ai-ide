// 2174 T114 (US10, FR-031–FR-033, SC-010): "?" opens the shortcut sheet and Escape closes it; Alt+N
// opens New session, AltGr+N does not, and neither fires in a text field or with a menu open; the New
// session FAB names its keys, Ctrl+K is left to the browser; axe passes on the open sheet.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { openAllSessions, openSettings, signIn, signInToDesk } from "./helpers";

/** Leaves the keyboard on the page body, outside any field. */
async function blur(page: Page) {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}

test("? opens the sheet listing every shortcut, and Escape closes it", async ({ page }) => {
  await signIn(page);
  await blur(page);
  await page.keyboard.press("Shift+Slash");
  const sheet = page.getByTestId("shortcut-sheet");
  await expect(sheet).toBeVisible();
  for (const id of ["sheet", "newSession", "next", "previous", "send", "newline", "olderMessage", "newerMessage", "close"]) await expect(sheet.getByTestId(`shortcut-row-${id}`)).toBeVisible();
  await expect(sheet.getByTestId("shortcut-row-newSession")).toContainText("Alt+N");
  await expect(sheet.getByTestId("shortcut-row-switcher")).toHaveCount(0);
  await expect(sheet).not.toContainText("Ctrl+K");
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
});

test("? opens the sheet on the Settings page too", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "appearance");
  await blur(page);
  await page.keyboard.press("Shift+Slash");
  await expect(page.getByTestId("shortcut-sheet")).toBeVisible();
});

test("? in a text field types the character and opens nothing", async ({ page }) => {
  await signIn(page);
  const filter = page.getByTestId("sidebar-filter");
  await filter.focus();
  await page.keyboard.press("Shift+Slash");
  await expect(filter).toHaveValue("?");
  await expect(page.getByTestId("shortcut-sheet")).toHaveCount(0);
});

test("Alt+N opens New session; AltGr+N, Alt+N in a text field and Alt+N under a menu do not", async ({ page }) => {
  await signIn(page);
  await blur(page);
  // AltGr is Ctrl+Alt to the page.
  await page.keyboard.press("Control+Alt+KeyN");
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
  await page.getByTestId("sidebar-filter").focus();
  await page.keyboard.press("Alt+KeyN");
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
  await page.getByTestId("account-menu").click();
  await expect(page.getByTestId("sign-out")).toBeVisible();
  await page.keyboard.press("Alt+KeyN");
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("sign-out")).toHaveCount(0);
  await blur(page);
  await page.keyboard.press("Alt+KeyN");
  await expect(page.getByTestId("new-session-dialog")).toBeVisible();
  // With the dialog open, "?" stays with it.
  await page.keyboard.press("Shift+Slash");
  await expect(page.getByTestId("shortcut-sheet")).toHaveCount(0);
});

test("the New session FAB names its shortcut, and there is no Go to", async ({ page }) => {
  await signIn(page);
  await expect(page.getByText("Go to…")).toHaveCount(0);
  // Ctrl+K stays the browser's (3069 FR-018).
  await blur(page);
  // The listener is in place before the key is sent, which can otherwise arrive first.
  const listener = await page.evaluateHandle(() => ({
    taken: new Promise<boolean>((done) => document.addEventListener("keydown", (e) => e.key === "k" && setTimeout(() => done(e.defaultPrevented)))),
  }));
  await page.keyboard.press("Control+k");
  expect(await listener.evaluate((l) => l.taken)).toBe(false);
  await page.getByTestId("drawer").getByTestId("new-session-fab").hover();
  await expect(page.getByTestId("tooltip")).toHaveText("New session (Alt+N)");
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("rail").getByTestId("new-session-fab").focus();
  await expect(page.getByTestId("tooltip")).toHaveText("New session (Alt+N)");
});

// 2232 T022 (US4 scenario 1, FR-006). Mutation: drop the no-daemon guard in `newSessionShortcut`
// (useSessionActions.tsx) and the dialog opens, so this fails.
test("Alt+N with no daemon online shows the no-daemon toast and creates no session", async ({ page }) => {
  await signInToDesk(page, "/?mock-daemons=offline");
  await openAllSessions(page);
  const sessions = await page.getByTestId("session-row").count();
  await blur(page);
  await page.keyboard.press("Alt+KeyN");
  await expect(page.getByTestId("no-daemon-toast")).toContainText("No daemon is connected");
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
  await expect(page.getByTestId("session-row")).toHaveCount(sessions);
});

for (const scheme of ["light", "dark"] as const) {
  test(`axe ARIA, names and contrast pass on the open shortcut sheet, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page);
    await blur(page);
    await page.keyboard.press("Shift+Slash");
    await expect(page.getByTestId("shortcut-sheet")).toBeVisible();
    const axe = new AxeBuilder({ page })
      .include('[data-testid="shortcut-sheet"]')
      .withRules(["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-required-children", "aria-required-parent", "aria-valid-attr-value", "aria-valid-attr", "list", "listitem"]);
    // The sheet has faded in before its colours are read.
    await expect.poll(async () => (await axe.analyze()).violations).toEqual([]);
  });
}
