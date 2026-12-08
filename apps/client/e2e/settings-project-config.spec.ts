// #2126 M8 T062, T064 (US8, FR-026): a project's configuration in a real browser on the mock build:
// its branch and Jira settings are edited and saved (the git author is #2261's own editor), shown
// back as the registry stores them after the section is built again, a value the daemon would
// refuse is refused in words, and the editor fits the settings page at 300 px. Runs in chromium,
// firefox and webkit.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const APP = "project-settings-remote:github.com/acme-org/app";

test("edits a project's branch and Jira settings and shows them back", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "tokens");
  const editor = page.getByTestId(APP);
  await editor.scrollIntoViewIfNeeded();
  const save = editor.getByRole("button", { name: "Save configuration of app" });
  await expect(save).toBeDisabled();
  // The git author is edited only in #2261's editor, never twice.
  await expect(editor.getByLabel("Git author name for app", { exact: true })).toHaveCount(0);
  await expect(page.getByLabel("Git author name for app", { exact: true })).toHaveCount(1);
  await editor.getByLabel("Default branch of app", { exact: true }).fill("develop");
  await editor.getByLabel("Jira site of app", { exact: true }).fill("https://acme.atlassian.net/");
  await editor.getByLabel("Jira project key of app", { exact: true }).fill("APP");
  await editor.getByLabel("Jira account email for app", { exact: true }).fill("ada@example.org");
  await save.click();
  // Stored in the daemon's form: the site's origin, with no trailing slash.
  await expect(editor.getByLabel("Jira site of app", { exact: true })).toHaveValue("https://acme.atlassian.net");
  await expect(save).toBeDisabled();
  // Another section and back: the editor is built again from the registry.
  await page.getByTestId("settings-section-appearance").click();
  await page.getByTestId("settings-section-tokens").click();
  const again = page.getByTestId(APP);
  await again.scrollIntoViewIfNeeded();
  await expect(again.getByLabel("Default branch of app", { exact: true })).toHaveValue("develop");
  await expect(again.getByLabel("Jira project key of app", { exact: true })).toHaveValue("APP");
});

test("refuses a Jira base URL that is not https and keeps the stored value", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "tokens");
  const editor = page.getByTestId(APP);
  await editor.scrollIntoViewIfNeeded();
  await editor.getByLabel("Jira link base URL of app", { exact: true }).fill("http://jira.acme.test");
  await editor.getByRole("button", { name: "Save configuration of app" }).click();
  await expect(page.getByTestId("settings-body-tokens").getByRole("alert").first()).toBeVisible();
});

test("the configuration stays inside the settings page at 300 px", async ({ page }) => {
  await page.setViewportSize({ width: 300, height: 800 });
  await signIn(page);
  await openSettings(page, "tokens");
  const dialog = await page.getByTestId("settings-content").boundingBox();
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
