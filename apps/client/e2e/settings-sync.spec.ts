// #2277 M1 T009 (US1, FR-001 to FR-003, FR-005, FR-025, SC-002): Settings' project list follows the
// sidebar in a real browser on the mock build. A project added by path or by URL (a clone) in the
// sidebar is listed in Settings, while Settings is open and after it is opened again; a forgotten
// one goes; one with a stored setting stays, marked placed nowhere, and is deleted after a
// confirmation. Runs in chromium, firefox and webkit.
import { expect, test, type Page } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const TOOL = "local:/srv/repos/sync-tool";
const WEB = "remote:github.com/acme-org/sync-web";

async function addProject(page: Page, by: "url" | "path", value: string): Promise<void> {
  await page.getByTestId("add-project-action").first().click();
  const dialog = page.getByTestId("add-project-dialog");
  await dialog.getByRole("radio", { name: by === "url" ? "GitHub URL" : "Path on the daemon" }).click();
  await page.getByTestId(`add-project-${by}`).fill(value);
  await dialog.getByRole("button", { name: "Add" }).click();
  await expect(dialog).toHaveCount(0);
}

async function forgetProject(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: `More actions for ${name}` }).click();
  await page.getByTestId("forget-project-action").click();
  await page.getByTestId("forget-project-dialog").getByRole("button", { name: "Forget" }).click();
  await expect(page.getByTestId("forget-project-dialog")).toHaveCount(0);
}

/** The browser's Back out of Settings, to the page it was opened from (the mock keeps its state). */
async function closeSettings(page: Page): Promise<void> {
  await page.goBack();
  if (new URL(page.url()).pathname === "/settings") await page.goBack();
  await expect(page.getByTestId("settings-page")).toHaveCount(0);
  await expect(page.getByTestId("add-project-action").first()).toBeVisible();
}

test("a project added in the sidebar is listed in Settings, and goes when forgotten", async ({ page }) => {
  await signIn(page);
  await addProject(page, "path", "/srv/repos/sync-tool");
  await addProject(page, "url", "https://github.com/acme-org/sync-web");
  await openSettings(page, "projects");
  const tool = page.getByTestId(`orchestrator-project-${TOOL}`);
  await expect(tool).toBeVisible();
  await expect(tool).toContainText("/srv/repos/sync-tool");
  await expect(page.getByTestId(`orchestrator-project-${WEB}`)).toBeVisible();
  await closeSettings(page);

  await forgetProject(page, "sync-tool");
  await openSettings(page, "projects");
  await expect(page.getByTestId(`orchestrator-project-${TOOL}`)).toHaveCount(0);
  await expect(page.getByTestId(`orchestrator-project-${WEB}`)).toBeVisible();
});

test("a forgotten project with a stored setting stays placed nowhere and is deleted after a confirmation", async ({ page }) => {
  await signIn(page);
  await addProject(page, "path", "/srv/repos/sync-tool");
  await openSettings(page, "projects");
  const row = page.getByTestId(`orchestrator-project-${TOOL}`);
  await row.scrollIntoViewIfNeeded();
  await row.getByLabel("Variable name for sync-tool", { exact: true }).fill("SYNC_MODE");
  await row.getByRole("button", { name: "Add variable to sync-tool" }).click();
  await expect(row.getByText("SYNC_MODE", { exact: true })).toBeVisible();
  await closeSettings(page);

  await forgetProject(page, "sync-tool");
  await openSettings(page, "projects");
  const kept = page.getByTestId(`orchestrator-project-${TOOL}`);
  await kept.scrollIntoViewIfNeeded();
  await expect(kept.getByTestId(`orchestrator-project-nowhere-${TOOL}`)).toContainText("Placed nowhere");
  await kept.getByRole("button", { name: "Delete sync-tool" }).click();
  const confirm = page.getByTestId(`orchestrator-project-delete-confirm-${TOOL}`);
  await expect(confirm).toContainText("cannot be undone");
  await confirm.getByRole("button", { name: "Delete project" }).click();
  await expect(page.getByTestId(`orchestrator-project-${TOOL}`)).toHaveCount(0);
});
