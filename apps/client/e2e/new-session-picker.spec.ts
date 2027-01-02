// 2310 M2 (US3; FR-005 to FR-010; SC-003): the redesigned worktree picker of New session against the
// mock. Typing a branch fragment, Down and Enter reach a worktree's Details with no pointer; Recent holds
// the selected worktree first and preselected; an offline daemon's worktrees are not listed; a selection
// that disappears stays pinned as unavailable; "+ New worktree…" starts the new-worktree flow from the
// home page and from Settings. Fails on M1's flat list: it has no Recent group, no arrow keys, no link.
import { expect, test, type Page } from "@playwright/test";
import { pushChange, signIn } from "./helpers";

const dialogOf = (page: Page) => page.getByTestId("new-session-dialog");
const tree = (page: Page) => page.getByTestId("sidebar-tree");
const picker = (page: Page) => dialogOf(page).getByTestId("new-session-picker");
const openPicker = async (page: Page) => {
  await page.getByTestId("new-session-fab").click();
  await expect(picker(page)).toBeVisible();
};
/** Selects the `feature-2` worktree of project-11 in the drawer, as the user does before New session. */
// The name, not the row's middle: feature-2 runs three sessions in parallel, so its row has a count badge (#1956).
const selectFeature2 = (page: Page) => tree(page).getByRole("treeitem", { name: /^feature-2, branch/ }).first().getByTestId("location-name").click();

test("start from the picker: a branch fragment, Down, Enter, then Start, no pointer on the list", async ({ page }) => {
  await signIn(page);
  await openPicker(page);
  const dialog = dialogOf(page);
  const search = dialog.getByTestId("new-session-location-search");
  await search.fill("feature/3");
  await search.press("ArrowDown");
  await search.press("Enter");
  await expect(dialog.getByTestId("new-session-start")).toBeVisible();
  await expect(dialog.getByText("project-11 / feature-3")).toBeVisible();
  await dialog.getByTestId("new-session-start").click();
  await expect(page.getByTestId("session-title")).toBeVisible();
  await expect(page.getByTestId("breadcrumb")).toContainText("feature-3");
});

test("the selected worktree is the Recent group, first and preselected, and not repeated under its project", async ({ page }) => {
  await signIn(page);
  await selectFeature2(page);
  await openPicker(page);
  await expect(picker(page).getByText("Recent", { exact: true })).toBeVisible();
  const rows = picker(page).getByRole("radio");
  await expect(rows.first()).toHaveAccessibleName(/^feature-2, project project-11, branch feature\/2/);
  await expect(rows.first()).toHaveAttribute("aria-checked", "true");
  // Six projects each have a feature-2 (branch feature/2): the Recent one is listed once, not twice.
  await expect(picker(page).getByRole("radio", { name: /branch feature\/2/ })).toHaveCount(6);
  // The six feature-2 worktrees differ by project in their accessible names (A-F1).
  const names = await picker(page).getByRole("radio", { name: /branch feature\/2/ }).evaluateAll((els) => els.map((el) => el.getAttribute("aria-label")));
  expect(new Set(names).size).toBe(6);
  await expect(picker(page).getByText("workstation").first()).toBeVisible();
});

test("a worktree on an offline daemon is not listed", async ({ page }) => {
  await signIn(page);
  await openPicker(page);
  await expect(picker(page).getByText("build-box").first()).toBeVisible();
  await pushChange(page, { kind: "daemon-status", daemonId: "d2", status: "offline" });
  await expect(picker(page).getByText("build-box")).toHaveCount(0);
  await expect(picker(page).getByText("workstation").first()).toBeVisible();
});

test("a selected worktree that is removed stays pinned as unavailable until another is picked", async ({ page }) => {
  await signIn(page);
  await selectFeature2(page);
  await openPicker(page);
  const next = dialogOf(page).getByTestId("new-session-next");
  await expect(next).toBeEnabled();
  await pushChange(page, { kind: "remove", entity: { type: "location", id: "d1-p1-l2" } });
  await expect(picker(page).getByText("Unavailable")).toBeVisible();
  await expect(next).toBeDisabled();
  await picker(page).getByRole("radio").nth(1).click();
  await expect(picker(page).getByText("Unavailable")).toHaveCount(0);
  await expect(next).toBeEnabled();
});

test("+ New worktree… on the home page starts the new-worktree flow and lands on Details", async ({ page }) => {
  await signIn(page);
  await openPicker(page);
  await dialogOf(page).getByTestId("new-session-new-worktree").click();
  await expect(dialogOf(page)).toHaveCount(0);
  await page.getByTestId("worktree-branch-name").fill("from-picker");
  await page.getByRole("button", { name: "Create" }).click();
  await expect(dialogOf(page).getByTestId("new-session-start")).toBeVisible();
  await expect(dialogOf(page).getByTestId("new-session-next")).toHaveCount(0);
  await expect(dialogOf(page).getByText("project-11 / from-picker")).toBeVisible();
});

test("+ New worktree… from Settings does the same", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await page.keyboard.press("Alt+KeyN");
  await expect(picker(page)).toBeVisible();
  await dialogOf(page).getByTestId("new-session-new-worktree").click();
  await page.getByTestId("worktree-branch-name").fill("from-settings");
  await page.getByRole("button", { name: "Create", exact: true }).click();
  await expect(dialogOf(page).getByTestId("new-session-start")).toBeVisible();
  await expect(dialogOf(page).getByText("project-11 / from-settings")).toBeVisible();
});

// #1737: the New session dialog offers a model for a Claude Code session, and the new session has it.
test("a model picked in the New session dialog is the new session's model", async ({ page }) => {
  await signIn(page);
  await openPicker(page);
  const dialog = dialogOf(page);
  await dialog.getByTestId("new-session-next").click();
  await expect(dialog.getByTestId("new-session-model-select")).toContainText("Default");
  await dialog.getByTestId("new-session-model-select").click();
  await page.getByTestId("new-session-model-select-opus").click();
  await expect(dialog.getByTestId("new-session-model-select")).toContainText("Opus");
  await dialog.getByRole("radio", { name: "Terminal" }).click();
  await expect(dialog.getByTestId("new-session-model-select")).toHaveCount(0);
  await dialog.getByRole("radio", { name: "claude_code" }).click();
  await dialog.getByTestId("new-session-start").click();
  await expect(page.getByTestId("session-title")).toBeVisible();
  await expect(page.getByTestId("composer-actions").getByTestId("composer-menu")).toHaveAccessibleName(/Model: Opus ·/);
});
