// #2126 T014 (US1, FR-002, FR-003, FR-014): the orchestrator's GitHub tokens section in a real
// browser, on the mock build: the value field is a password field the browser does not autofill,
// it is empty after saving and the value is nowhere on the page; the section fits the page. Since
// 2174 T067 the tokens live in Settings › Tokens, a page, not the settings dialog.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const VALUE = "github_pat_E2E_SECRET";

test("adds a token through a password field that is cleared after saving", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "tokens");
  const section = page.getByTestId("settings-orchestrator-tokens");
  await section.scrollIntoViewIfNeeded();
  await expect(section.getByTestId("settings-orchestrator-tokens-security")).toBeVisible();
  const value = section.getByLabel("Token value", { exact: true });
  await expect(value).toHaveAttribute("type", "password");
  await expect(value).toHaveAttribute("autocomplete", /off|new-password/);
  await section.getByLabel("Token name", { exact: true }).fill("acme");
  await value.fill(VALUE);
  await section.getByLabel("Repository owner (optional)", { exact: true }).fill("acme-org");
  await section.getByRole("button", { name: "Add token" }).click();
  await expect(section.getByTestId("orchestrator-token-acme")).toContainText("for acme-org");
  await expect(value).toHaveValue("");
  expect(await page.content()).not.toContain(VALUE);
});

test("the section stays inside the page at 300 px", async ({ page }) => {
  await page.setViewportSize({ width: 300, height: 800 });
  await signIn(page);
  await openSettings(page, "tokens");
  const dialog = await page.getByTestId("settings-panel-tokens").boundingBox();
  const section = page.getByTestId("settings-orchestrator-tokens");
  await section.scrollIntoViewIfNeeded();
  const box = await section.boundingBox();
  expect(dialog).not.toBeNull();
  expect(box).not.toBeNull();
  expect(box!.x).toBeGreaterThanOrEqual(dialog!.x - 1);
  expect(box!.x + box!.width).toBeLessThanOrEqual(dialog!.x + dialog!.width + 1);
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});

// #2126 T030 (SC-001): a second token stored and a project mapped to it, with no daemon involved.
test("maps a project to a second token", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "tokens");
  const section = page.getByTestId("settings-orchestrator-tokens");
  await section.scrollIntoViewIfNeeded();
  for (const name of ["first", "second"]) {
    await section.getByLabel("Token name", { exact: true }).fill(name);
    await section.getByLabel("Token value", { exact: true }).fill(`github_pat_${name}`);
    await section.getByRole("button", { name: "Add token" }).click();
    await expect(section.getByTestId(`orchestrator-token-${name}`)).toBeVisible();
  }
  await page.getByTestId("settings-section-projects").click();
  const project = page.getByTestId("orchestrator-project-remote:github.com/acme-org/app");
  await project.scrollIntoViewIfNeeded();
  await project.getByRole("button", { name: "Use token second for app" }).click();
  await expect(project).toContainText("Token: second");
  await page.getByTestId("settings-section-tokens").click();
  await expect(section.getByTestId("orchestrator-token-second")).toContainText("Used by: remote:github.com/acme-org/app");
});
