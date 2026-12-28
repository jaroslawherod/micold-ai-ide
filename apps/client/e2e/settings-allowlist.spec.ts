// #2175 T107a (US13, FR-044, FR-045, FR-048): a project's environment allowlist in a real browser on
// the mock build: a name is added and removed, a reserved name is refused in words and the section
// fits the settings page at 300 px. Runs in chromium, firefox and webkit with the geometry gates.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const APP = "orchestrator-project-remote:github.com/acme-org/app";

test("adds and removes an allowlist name and refuses a reserved one", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  const project = page.getByTestId(APP);
  await project.scrollIntoViewIfNeeded();
  const editor = project.getByTestId("env-allowlist-app");
  await editor.getByLabel("Variable name for app", { exact: true }).fill("SECRET_PROBE");
  await editor.getByRole("button", { name: "Add variable to app" }).click();
  await expect(editor).toContainText("SECRET_PROBE");
  await expect(editor.getByLabel("Variable name for app", { exact: true })).toHaveValue("");
  await editor.getByLabel("Variable name for app", { exact: true }).fill("GH_TOKEN");
  await editor.getByRole("button", { name: "Add variable to app" }).click();
  // The refusal is shown for the whole projects section, not inside the project card.
  const refusal = page.getByTestId("settings-body-projects").getByRole("alert");
  await expect(refusal.filter({ hasText: "set by the daemon or carries a credential" })).toBeVisible();
  await editor.getByRole("button", { name: "Remove SECRET_PROBE from app" }).click();
  await expect(editor).not.toContainText("SECRET_PROBE");
});

test("the allowlist stays inside the settings page at 300 px", async ({ page }) => {
  await page.setViewportSize({ width: 300, height: 800 });
  await signIn(page);
  await openSettings(page, "projects");
  const dialog = await page.getByTestId("settings-panel-projects").boundingBox();
  const editor = page.getByTestId("env-allowlist-app");
  await editor.scrollIntoViewIfNeeded();
  const box = await editor.boundingBox();
  expect(dialog).not.toBeNull();
  expect(box).not.toBeNull();
  expect(box!.x).toBeGreaterThanOrEqual(dialog!.x - 1);
  expect(box!.x + box!.width).toBeLessThanOrEqual(dialog!.x + dialog!.width + 1);
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});
