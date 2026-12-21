// 2310 M1 (US1, US2; FR-001 to FR-003, FR-011 to FR-016; SC-001, SC-002): a worktree row's New session
// action opens the dialog on its Details step, which fits 1280x720 without scrolling. Fails on a build
// without the row action: `location-new-session` does not exist there.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { pushChange, signIn } from "./helpers";

const tree = (page: Page) => page.getByTestId("sidebar-tree");
const worktree = (page: Page, name: string) => tree(page).getByRole("treeitem", { name: new RegExp(`^${name}, branch`) }).first();
const dialogOf = (page: Page) => page.getByTestId("new-session-dialog");

test("start from a worktree row: two interactions, in exactly that worktree", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await signIn(page);
  await worktree(page, "feature-2").getByRole("button", { name: "New session in feature-2" }).click();
  const dialog = dialogOf(page);
  await expect(dialog.getByTestId("new-session-next")).toHaveCount(0);
  await expect(dialog.getByText("project-11 / feature-2")).toBeVisible();
  await dialog.getByTestId("new-session-start").click();
  await expect(page.getByTestId("session-header")).toBeVisible();
  await expect(dialog).toHaveCount(0);
  const created = worktree(page, "feature-2");
  await expect(created).toHaveAttribute("aria-expanded", "true");
  await expect(tree(page).locator('[data-testid="session-row"][aria-current="page"]')).toHaveCount(1);
});

test("the keyboard reaches New session on a focused row: Shift+F10, then Enter", async ({ page }) => {
  await signIn(page);
  await worktree(page, "feature-2").focus();
  await page.keyboard.press("Shift+F10");
  await expect(worktree(page, "feature-2").getByTestId("location-new-session")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(dialogOf(page).getByText("project-11 / feature-2")).toBeVisible();
  await expect(dialogOf(page).getByTestId("new-session-start")).toBeVisible();
});

test("the context-menu key reaches it too", async ({ page }) => {
  await signIn(page);
  await worktree(page, "feature-2").focus();
  await page.keyboard.press("ContextMenu");
  await expect(worktree(page, "feature-2").getByTestId("location-new-session")).toBeFocused();
});

test("a worktree on a daemon that went offline has no New session action", async ({ page }) => {
  await signIn(page);
  await expect(worktree(page, "feature-2").getByTestId("location-new-session")).toBeVisible();
  await pushChange(page, { kind: "daemon-status", daemonId: "d1", status: "offline" });
  await expect(worktree(page, "feature-2").getByTestId("location-new-session")).toHaveCount(0);
});

test("Details fits 1280x720 without scrolling, every control and Start in view", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await signIn(page);
  await worktree(page, "feature-2").getByTestId("location-new-session").click();
  const dialog = dialogOf(page);
  await expect(dialog.getByTestId("new-session-mode-select")).toBeVisible();
  for (const id of ["new-session-change", "new-session-agent", "new-session-mode-select", "new-session-first-prompt", "new-session-cancel", "new-session-start"]) {
    await expect(dialog.getByTestId(id)).toBeInViewport({ ratio: 1 });
  }
  const scrolls = await dialog.evaluate((el) => [el, ...Array.from(el.querySelectorAll("*"))].some((n) => n.scrollHeight > n.clientHeight + 1 && ["auto", "scroll"].includes(getComputedStyle(n).overflowY)));
  expect(scrolls).toBe(false);
  expect(await dialog.evaluate((el) => el.scrollHeight <= el.clientHeight)).toBe(true);
});

test("the agent row selects one agent; Terminal hides the mode and the prompt; the mode shows its hint", async ({ page }) => {
  await signIn(page);
  await worktree(page, "feature-2").getByTestId("location-new-session").click();
  const dialog = dialogOf(page);
  await expect(dialog.getByRole("radio", { name: "claude_code" })).toHaveAttribute("aria-checked", "true");
  await expect(dialog.getByText(/classifier approves routine requests/)).toBeVisible();
  await dialog.getByTestId("new-session-mode-select").click();
  // The menu opens in a portal, outside the dialog's element.
  await page.getByTestId("new-session-mode-select-plan").click();
  await expect(dialog.getByTestId("new-session-mode-select")).toContainText("Plan");
  await dialog.getByRole("radio", { name: "Terminal" }).click();
  await expect(dialog.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
  await expect(dialog.getByTestId("new-session-mode-select")).toHaveCount(0);
  await expect(dialog.getByTestId("new-session-first-prompt")).toHaveCount(0);
  await dialog.getByRole("radio", { name: "codex" }).click();
  await page.keyboard.press("ArrowLeft");
  await expect(dialog.getByRole("radio", { name: "claude_code" })).toHaveAttribute("aria-checked", "true");
});

for (const scheme of ["light", "dark"] as const) {
  test(`axe passes on the Details step, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page);
    await worktree(page, "feature-2").getByTestId("location-new-session").click();
    await expect(dialogOf(page).getByTestId("new-session-mode-select")).toBeVisible();
    const rules = ["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr", "aria-allowed-role", "label"];
    const result = await new AxeBuilder({ page }).include('[data-testid="new-session-dialog"]').withRules(rules).analyze();
    expect(result.violations).toEqual([]);
  });
}

test("at phone width the Details step stays inside the screen and Start works", async ({ page }) => {
  await page.setViewportSize({ width: 400, height: 800 });
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("modal-drawer").getByRole("treeitem", { name: /^feature-2, branch/ }).first().getByTestId("location-new-session").click();
  const dialog = dialogOf(page);
  const box = (await dialog.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(400);
  await dialog.getByTestId("new-session-start").click();
  await expect(page.getByTestId("session-header")).toBeVisible();
});
