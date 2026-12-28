// 2198 M3 (US3, FR-009): `Choice` reporting its checked state and `{issue_body}` in the first-prompt prefill. (The Alt+N
// toast with no daemon and `?` / Alt+N in a terminal moved to shortcuts.spec.ts and terminal.spec.ts, 2232;
// the settings drawer under 600 px gave way to the index row of #2277 M2, settings-layout.spec.ts.)
import { expect, test } from "@playwright/test";
import { signIn, storePromptTemplate } from "./helpers";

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
