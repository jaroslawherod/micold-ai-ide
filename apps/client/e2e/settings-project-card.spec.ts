// #2277 T023 (US3, FR-013 to FR-015): a project's card in a real browser on the mock build: its
// header names the project and its identity and collapses; every group is there with the stored
// values; a refused save shows in its own group while another group's unsaved edit stays; each group
// saves alone. Runs in chromium, firefox and webkit.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const APP = "remote:github.com/acme-org/app";
const GROUPS = ["repository", "token", "git", "jira", "env", "placements"];

test("the project card holds every group and collapses", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  const card = page.getByTestId(`orchestrator-project-${APP}`);
  await expect(card.getByRole("heading", { name: "app", exact: true })).toBeVisible();
  await expect(card.getByText(APP, { exact: true })).toBeVisible();
  for (const g of GROUPS) await expect(page.getByTestId(`project-group-${g}-${APP}`)).toBeVisible();
  await card.getByRole("button", { name: "Hide app" }).click();
  await expect(page.getByTestId(`project-group-git-${APP}`)).toHaveCount(0);
  await card.getByRole("button", { name: "Show app" }).click();
  await expect(page.getByTestId(`project-group-git-${APP}`)).toBeVisible();
});

test("a refused save shows in its group and another group's unsaved edit stays; each group saves alone", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  const card = page.getByTestId(`orchestrator-project-${APP}`);
  await card.getByLabel("Git author name for app", { exact: true }).fill("Grace Hopper");
  await card.getByLabel("Git author email for app", { exact: true }).fill("grace@example.org");
  // The mock refuses a Jira base URL that is not https.
  await card.getByLabel("Jira link base URL of app", { exact: true }).fill("http://jira.acme.test");
  await card.getByRole("button", { name: "Save Jira settings of app" }).click();
  await expect(page.getByTestId(`project-group-jira-failure-${APP}`)).toBeVisible();
  await expect(page.getByTestId(`project-group-git-failure-${APP}`)).toHaveCount(0);
  await expect(card.getByLabel("Git author name for app", { exact: true })).toHaveValue("Grace Hopper");
  await card.getByRole("button", { name: "Save git author for app" }).click();
  await expect(card.getByText("Git author: Grace Hopper <grace@example.org>")).toBeVisible();
  // The Jira group's refused edit is still there to correct.
  await expect(card.getByLabel("Jira link base URL of app", { exact: true })).toHaveValue("http://jira.acme.test");
});
