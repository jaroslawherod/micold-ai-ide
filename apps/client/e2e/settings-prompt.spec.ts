// #2277 T032 (US4, FR-016 to FR-018): a project's default prompt in a real browser on the mock
// build: set it, see the limit, see a refusal's text with the edit kept, save, clear. Runs in
// chromium, firefox and webkit.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const APP = "remote:github.com/acme-org/app";

test("a project's default prompt is set, refused, and cleared in its card", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  const group = page.getByTestId(`project-group-prompt-${APP}`);
  const field = group.getByLabel("Default prompt of app", { exact: true });
  await expect(group.getByRole("heading", { name: "Default prompt" })).toBeVisible();
  await expect(page.getByTestId(`project-prompt-count-${APP}`)).toHaveText("0 of 8000 characters");

  // A refusal names the placeholder, and the edit stays to correct.
  await field.fill("Fix {nope}");
  await group.getByRole("button", { name: "Save default prompt of app" }).click();
  await expect(page.getByTestId(`project-group-prompt-failure-${APP}`)).toContainText("Unknown placeholder {nope}");
  await expect(field).toHaveValue("Fix {nope}");

  await field.fill("Fix {issue_title} on {branch}");
  await expect(page.getByTestId(`project-prompt-count-${APP}`)).toHaveText("29 of 8000 characters");
  await group.getByRole("button", { name: "Save default prompt of app" }).click();
  await expect(page.getByTestId(`project-prompt-saved-${APP}`)).toBeVisible();
  await expect(page.getByTestId(`project-group-prompt-failure-${APP}`)).toHaveCount(0);

  // Clearing empties the field and the stored text.
  await group.getByRole("button", { name: "Clear default prompt of app" }).click();
  await expect(field).toHaveValue("");
  await expect(page.getByTestId(`project-prompt-count-${APP}`)).toHaveText("0 of 8000 characters");
});
