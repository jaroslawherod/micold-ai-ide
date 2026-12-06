// Adding a project against the mock (#2121, #2061 US2): the dialog's refusal and success paths and its
// Polish text, the UI behaviour the real-stack suite used to assert. The mock refuses a path with a
// `not-a-repo` part as a path that is not a git repository.
import { expect, test } from "@playwright/test";
import { signIn, startInLocale } from "./helpers";

test("a refused path shows an alert and keeps the dialog; a valid one adds the project", async ({ page }) => {
  await signIn(page);
  await page.getByRole("button", { name: "Add project" }).click();
  const dialog = page.getByTestId("add-project-dialog");
  await dialog.getByRole("radio", { name: "Path on the daemon" }).click();
  await page.getByTestId("add-project-path").fill("/srv/not-a-repo/demo");
  await dialog.getByRole("button", { name: "Add" }).click();
  await expect(dialog.getByRole("alert")).toBeVisible();
  await page.getByTestId("add-project-path").fill("/srv/repos/fresh-repo");
  await dialog.getByRole("button", { name: "Add" }).click();
  await expect(page.getByTestId("project-header").filter({ hasText: "fresh-repo" })).toBeVisible();
  await expect(dialog).toHaveCount(0);
});

test("the dialog is in Polish after the locale changes", async ({ page }) => {
  await startInLocale(page, "pl");
  await signIn(page);
  await page.getByTestId("add-project-action").first().click();
  await expect(page.getByTestId("add-project-dialog")).toContainText("Dodaj projekt");
  await expect(page.getByTestId("add-project-dialog")).toContainText("Ścieżka na demonie");
});
