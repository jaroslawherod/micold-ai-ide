// 2198 M3 (US3, FR-008, FR-009): a settings drawer under 600 px, `Choice` reporting its checked state,
// Edit waiting for the daemon's editability, `{issue_body}` in the first-prompt prefill, the Alt+N
// toast with no daemon online, and `?` / Alt+N reaching a focused terminal.
import { expect, test } from "@playwright/test";
import { openSettings, setStartupEditable, signIn, storePromptTemplate } from "./helpers";

test("below 600 px a drawer button opens the settings sections and picks one", async ({ page }) => {
  await page.setViewportSize({ width: 400, height: 800 });
  await signIn(page);
  await openSettings(page, "appearance");
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  await page.getByTestId("settings-drawer-open").click();
  const drawer = page.getByTestId("modal-drawer");
  await expect(drawer).toBeVisible();
  await drawer.getByTestId("settings-section-daemons").click();
  await expect(page.getByTestId("settings-body-daemons")).toBeVisible();
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
});

test("the settings drawer does not stay open when the page widens and narrows again", async ({ page }) => {
  await page.setViewportSize({ width: 400, height: 800 });
  await signIn(page);
  await openSettings(page, "appearance");
  await page.getByTestId("settings-drawer-open").click();
  await expect(page.getByTestId("modal-drawer")).toBeVisible();
  await page.setViewportSize({ width: 1200, height: 800 });
  await expect(page.getByTestId("settings-drawer-open")).toHaveCount(0);
  await page.setViewportSize({ width: 400, height: 800 });
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
});

test("a Choice reports its checked state to assistive tech", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("new-worktree-action").first().click();
  const dialog = page.getByTestId("new-worktree-dialog");
  await expect(dialog.getByRole("radio", { name: "New branch" })).toHaveAttribute("aria-checked", "true");
  await expect(dialog.getByRole("radio", { name: "From a GitHub issue" })).toHaveAttribute("aria-checked", "false");
  await dialog.getByRole("radio", { name: "From a GitHub issue" }).click();
  await expect(dialog.getByRole("radio", { name: "From a GitHub issue" })).toHaveAttribute("aria-checked", "true");
  await expect(dialog.getByRole("radio", { name: "New branch" })).toHaveAttribute("aria-checked", "false");
});

test("Edit on the start script shows once the daemon says it is editable", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "daemons");
  await expect(page.getByTestId("settings-startup-d1").getByRole("button", { name: "Edit" })).toBeVisible();
});

test("Edit on the start script never shows for a read-only daemon", async ({ page }) => {
  await signIn(page);
  await setStartupEditable(page, false);
  await openSettings(page, "daemons");
  const group = page.getByTestId("settings-startup-d1");
  await expect(group.getByTestId("startup-read-only-d1")).toBeVisible();
  await expect(group.getByRole("button", { name: "Edit" })).toHaveCount(0);
});

test("a worktree made from an issue prefills the issue body into the first prompt", async ({ page }) => {
  await signIn(page);
  await storePromptTemplate(page, "Fix {issue_title}: {issue_body}");
  await page.getByTestId("new-worktree-action").first().click();
  const dialog = page.getByTestId("new-worktree-dialog");
  await dialog.getByRole("radio", { name: "From a GitHub issue" }).click();
  await dialog.getByRole("radio", { name: /#42 Login crashes/ }).click();
  await page.getByRole("button", { name: "Create" }).click();
  await expect(page.getByTestId("new-session-dialog")).toBeVisible();
  await expect(page.getByTestId("new-session-first-prompt")).toHaveValue("Fix Login crashes on an empty password: Submitting an empty password crashes the login form.");
});

test("Alt+N with no daemon online opens no dialog and shows a toast", async ({ page }) => {
  await page.goto("/?mock-daemons=offline");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Alt+KeyN");
  await expect(page.getByTestId("no-daemon-toast")).toContainText("No daemon is online");
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
});

// A regression guard: `?` and Alt+N already reached a focused terminal (`keptByTarget`) before M3.
test("? and Alt+N typed in a focused terminal reach it and open no overlay", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").nth(1).click();
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("q? ");
  await page.keyboard.press("Alt+KeyN");
  await expect(page.locator(".xterm:visible .xterm-rows")).toContainText("q?");
  await expect(page.getByTestId("shortcut-sheet")).toHaveCount(0);
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
});
