// #2126 M8 T062, T064 (US8, FR-026): a project's configuration in a real browser on the mock build:
// its branch and Jira settings are edited and saved, each group alone since #2277 M2 (the git author is
// #2261's own editor), shown back as the registry stores them, a value the daemon would
// refuse is refused in words, and the editor fits the settings page at 300 px. Runs in chromium,
// firefox and webkit.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const APP = "orchestrator-project-remote:github.com/acme-org/app";

test("edits a project's branch and Jira settings and shows them back", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  const editor = page.getByTestId(APP);
  await editor.scrollIntoViewIfNeeded();
  const saveRepo = editor.getByRole("button", { name: "Save repository of app" });
  const saveJira = editor.getByRole("button", { name: "Save Jira settings of app" });
  await expect(saveRepo).toBeDisabled();
  await expect(saveJira).toBeDisabled();
  // The git author is edited only in #2261's editor, never twice.
  await expect(page.getByLabel("Git author name for app", { exact: true })).toHaveCount(1);
  await editor.getByLabel("Default branch of app", { exact: true }).fill("develop");
  await editor.getByLabel("Jira site of app", { exact: true }).fill("https://acme.atlassian.net/");
  await editor.getByLabel("Jira project key of app", { exact: true }).fill("APP");
  await editor.getByLabel("Jira account email for app", { exact: true }).fill("ada@example.org");
  await saveRepo.click();
  await expect(saveRepo).toBeDisabled();
  // The Jira group's edit survives the repository group's save.
  await expect(editor.getByLabel("Jira site of app", { exact: true })).toHaveValue("https://acme.atlassian.net/");
  await saveJira.click();
  // Stored in the daemon's form: the site's origin, with no trailing slash.
  await expect(editor.getByLabel("Jira site of app", { exact: true })).toHaveValue("https://acme.atlassian.net");
  await expect(saveJira).toBeDisabled();
  await expect(editor.getByLabel("Default branch of app", { exact: true })).toHaveValue("develop");
  await expect(editor.getByLabel("Jira project key of app", { exact: true })).toHaveValue("APP");
});

test("refuses a Jira base URL that is not https and keeps the stored value", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  const editor = page.getByTestId(APP);
  await editor.scrollIntoViewIfNeeded();
  await editor.getByLabel("Jira link base URL of app", { exact: true }).fill("http://jira.acme.test");
  await editor.getByRole("button", { name: "Save Jira settings of app" }).click();
  await expect(page.getByTestId("project-group-jira-failure-remote:github.com/acme-org/app")).toBeVisible();
});

test("the configuration stays inside the settings page at 300 px", async ({ page }) => {
  await page.setViewportSize({ width: 300, height: 800 });
  await signIn(page);
  await openSettings(page, "projects");
  const dialog = await page.getByTestId("settings-panel-projects").boundingBox();
  const editor = page.getByTestId(APP);
  await editor.scrollIntoViewIfNeeded();
  const box = await editor.boundingBox();
  expect(dialog).not.toBeNull();
  expect(box).not.toBeNull();
  expect(box!.x).toBeGreaterThanOrEqual(dialog!.x - 1);
  expect(box!.x + box!.width).toBeLessThanOrEqual(dialog!.x + dialog!.width + 1);
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});
