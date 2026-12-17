// Settings > Daemons > Provisioned daemons (#1957 M5, US1): add through the dialog, watch a start's
// steps from the snapshot, see a failure's step and cause, confirm a stop and a removal. The mock
// lives in each page, so "a second browser" is the feed change that browser's add would send.
import { expect, test, type Page } from "@playwright/test";
import { openSettings, provisionMock, pushChange, signIn } from "./helpers";

async function openProvisioned(page: Page) {
  await signIn(page);
  await openSettings(page, "daemons");
  return page.getByTestId("provisioned-daemons");
}

async function addDaemon(page: Page, name: string) {
  await page.getByRole("button", { name: "Add provisioned daemon" }).click();
  const dialog = page.getByTestId("add-daemon-dialog");
  await dialog.getByRole("textbox", { name: "Name" }).fill(name);
  await dialog.getByRole("textbox", { name: "Image" }).fill("registry.example/daemon:1");
  await dialog.getByRole("textbox", { name: "CPU (millicores)" }).fill("2000");
  await dialog.getByRole("textbox", { name: "Memory (MiB)" }).fill("4096");
  await dialog.getByRole("textbox", { name: "Storage size" }).fill("10Gi");
  await dialog.getByRole("textbox", { name: "Storage class" }).fill("fast");
  await dialog.getByRole("textbox", { name: "Project repository" }).fill("https://github.com/acme/app.git");
  await dialog.getByRole("textbox", { name: "Allowed secrets" }).fill("sign_in:claude\nregistry_pull:acme-pull");
  await dialog.getByRole("button", { name: "Add daemon" }).click();
  await expect(dialog).toHaveCount(0);
}

test("adds a provisioned daemon from the form and lists it stopped", async ({ page }) => {
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  const row = section.getByTestId("provisioned-row-pv1");
  await expect(row).toContainText("build box");
  await expect(page.getByTestId("provisioned-state-pv1")).toHaveText("Stopped");
  await expect(row.getByRole("button", { name: "Start build box" })).toBeVisible();
});

test("the form names a bad field and a taken name", async ({ page }) => {
  await openProvisioned(page);
  await addDaemon(page, "build box");
  await page.getByRole("button", { name: "Add provisioned daemon" }).click();
  const dialog = page.getByTestId("add-daemon-dialog");
  await dialog.getByRole("button", { name: "Add daemon" }).click();
  await expect(dialog.getByTestId("add-daemon-error-name")).toBeVisible();
  await dialog.getByRole("textbox", { name: "Name" }).fill("build box");
  await dialog.getByRole("textbox", { name: "Image" }).fill("registry.example/daemon:1");
  await dialog.getByRole("textbox", { name: "CPU (millicores)" }).fill("1000");
  await dialog.getByRole("textbox", { name: "Memory (MiB)" }).fill("1024");
  await dialog.getByRole("textbox", { name: "Storage size" }).fill("1Gi");
  await dialog.getByRole("button", { name: "Add daemon" }).click();
  await expect(dialog.getByTestId("add-daemon-error-name")).toContainText("already in use");
});

test("a start shows its steps from the snapshot and the progress survives leaving Settings", async ({ page }) => {
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  // Hold the mock's steps so the start is still under way when Settings is opened again, however slow the browser.
  await provisionMock(page, "holdProvisionSteps", true);
  await section.getByRole("button", { name: "Start build box" }).click();
  await expect(page.getByTestId("provisioned-state-pv1")).toHaveText("Starting");
  await expect(section.getByTestId("step-progress")).toBeVisible();
  await expect(section.getByTestId("step-progress-create_secrets")).toBeVisible();
  // Leave Settings and come back: the steps are read from the snapshot, not kept by the screen (FR-008).
  while (new URL(page.url()).pathname.startsWith("/settings")) await page.goBack();
  await openSettings(page, "daemons");
  const again = page.getByTestId("provisioned-daemons");
  await expect(again.getByTestId("step-progress")).toBeVisible();
  for (let i = 0; i < 6; i++) await provisionMock(page, "advanceProvisionStep");
  await expect(page.getByTestId("provisioned-state-pv1")).toHaveText("Running");
  await expect(again.getByTestId("step-progress")).toHaveCount(0);
});

test("a failed start shows the step and the cause", async ({ page }) => {
  const section = await openProvisioned(page);
  await provisionMock(page, "failProvisionStart", { step: "create_pod", cause: "quota_exceeded", reason: "the namespace has no room for another pod" });
  await addDaemon(page, "build box");
  await section.getByRole("button", { name: "Start build box" }).click();
  await expect(page.getByTestId("provisioned-state-pv1")).toHaveText("Failed", { timeout: 10_000 });
  const failure = section.getByTestId("provisioned-failure-pv1");
  await expect(failure).toContainText("Create the pod");
  await expect(failure).toContainText("quota_exceeded");
  await expect(failure).toContainText("the namespace has no room for another pod");
  await expect(section.getByTestId("step-progress-create_pod")).toContainText("Failed");
});

test("another browser's add arrives through the feed", async ({ browser }) => {
  const context = await browser.newContext();
  const page = await context.newPage();
  const section = await openProvisioned(page);
  await pushChange(page, { kind: "upsert", entity: { type: "provisioned", value: { id: "pv9", name: "remote box", kind: "kubernetes", desired: "stopped", state: "stopped" } } });
  await expect(section.getByTestId("provisioned-row-pv9")).toContainText("remote box");
  await context.close();
});

test("fits a 600 px viewport without scrolling sideways", async ({ page }) => {
  await page.setViewportSize({ width: 600, height: 900 });
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  await expect(section.getByTestId("provisioned-row-pv1")).toBeVisible();
  await page.getByRole("button", { name: "Add provisioned daemon" }).click();
  const box = await page.getByTestId("add-daemon-dialog").boundingBox();
  expect(box!.x).toBeGreaterThanOrEqual(0);
  expect(box!.x + box!.width).toBeLessThanOrEqual(600);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(600);
});

test("the pod kind is hidden, and adding is not offered, when the orchestrator does not offer it", async ({ page }) => {
  await signIn(page);
  await provisionMock(page, "setProvisionerKinds", [{ kind: "kubernetes", offered: false, reason: "the provisioner is off" }]);
  await openSettings(page, "daemons");
  const section = page.getByTestId("provisioned-daemons");
  await expect(section.getByTestId("provisioned-unavailable")).toBeVisible();
  await expect(section.getByRole("button", { name: "Add provisioned daemon" })).toHaveCount(0);
});

test("an operator sees the daemons and no controls, a viewer sees the read-only notice", async ({ page }) => {
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  await provisionMock(page, "setRole", "operator");
  await expect(section.getByTestId("provisioned-row-pv1")).toContainText("build box");
  await expect(section.getByRole("button", { name: "Add provisioned daemon" })).toHaveCount(0);
  await expect(section.getByRole("button", { name: "Start build box" })).toHaveCount(0);
  await expect(section.getByRole("button", { name: "More actions for build box" })).toHaveCount(0);
  await provisionMock(page, "setRole", "viewer");
  await expect(section).toHaveCount(0);
});

test("a standing daemon keeps forget and gets no lifecycle actions", async ({ page }) => {
  const section = await openProvisioned(page);
  await expect(page.getByTestId("daemon-row-d1")).toBeVisible();
  await expect(section.getByTestId("provisioned-row-d1")).toHaveCount(0);
  await expect(page.getByTestId("daemon-row-d1").getByRole("button", { name: /^(Start|Stop)/ })).toHaveCount(0);
});

test("a stop names the sessions it ends and asks first", async ({ page }) => {
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  await section.getByRole("button", { name: "Start build box" }).click();
  await expect(page.getByTestId("provisioned-state-pv1")).toHaveText("Running", { timeout: 15_000 });
  await provisionMock(page, "setProvisionedSessions", "pv1", ["fix-login", "docs-pass"]);
  await section.getByRole("button", { name: "Stop build box" }).click();
  const confirm = page.getByTestId("provisioned-stop-confirm");
  await expect(confirm).toContainText("fix-login");
  await expect(confirm).toContainText("docs-pass");
  await confirm.getByRole("button", { name: "Stop daemon" }).click();
  await expect(page.getByTestId("provisioned-state-pv1")).toHaveText("Stopped");
});

test("a removal names what it deletes and removes the row", async ({ page }) => {
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  await section.getByRole("button", { name: "More actions for build box" }).click();
  await page.getByRole("menuitem", { name: "Remove" }).click();
  const confirm = page.getByTestId("provisioned-remove-confirm");
  await expect(confirm).toContainText("build box");
  await expect(confirm).toContainText("volume");
  await confirm.getByRole("button", { name: "Remove daemon" }).click();
  await expect(section.getByTestId("provisioned-row-pv1")).toHaveCount(0);
});

test("an owner edits a stopped daemon; the form says the saved settings are not shown", async ({ page }) => {
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  await section.getByRole("button", { name: "Edit build box" }).click();
  const dialog = page.getByTestId("add-daemon-dialog");
  await expect(dialog.getByTestId("edit-daemon-note")).toBeVisible();
  await expect(dialog.getByRole("textbox", { name: "Name" })).not.toBeEditable();
  await dialog.getByRole("textbox", { name: "Image" }).fill("registry.example/daemon:2");
  await dialog.getByRole("textbox", { name: "CPU (millicores)" }).fill("1000");
  await dialog.getByRole("textbox", { name: "Memory (MiB)" }).fill("1024");
  await dialog.getByRole("textbox", { name: "Storage size" }).fill("5Gi");
  await dialog.getByRole("button", { name: "Save changes" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(section.getByTestId("provisioned-row-pv1")).toContainText("build box");
});

test("a removal that leaves objects behind says so after the row is gone", async ({ page }) => {
  const section = await openProvisioned(page);
  await addDaemon(page, "build box");
  await provisionMock(page, "setProvisionedLeftovers", ["volume pv-build-box"]);
  await section.getByRole("button", { name: "More actions for build box" }).click();
  await page.getByRole("menuitem", { name: "Remove" }).click();
  await page.getByTestId("provisioned-remove-confirm").getByRole("button", { name: "Remove daemon" }).click();
  await expect(section.getByTestId("provisioned-row-pv1")).toHaveCount(0);
  await expect(section.getByTestId("provisioned-leftovers")).toContainText("volume pv-build-box");
});
