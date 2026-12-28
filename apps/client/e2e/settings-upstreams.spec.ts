// #2175 M16 T116a (US12, FR-037, FR-038): the orchestrator's upstream credentials section in a real
// browser, on the mock build: the value field is a password field the browser does not autofill, it
// is empty after saving and the value is nowhere on the page; a project is mapped to the credential;
// the section fits the page at 300 px. Runs in chromium, firefox and webkit.
import { expect, test } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const VALUE = "upstream_E2E_SECRET";

test("adds an upstream through a password field that is cleared after saving and maps a project", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "tokens");
  const section = page.getByTestId("settings-orchestrator-upstreams");
  await section.scrollIntoViewIfNeeded();
  await expect(section.getByTestId("settings-orchestrator-upstreams-security")).toBeVisible();
  const value = section.getByLabel("Upstream value", { exact: true });
  await expect(value).toHaveAttribute("type", "password");
  await expect(value).toHaveAttribute("autocomplete", /off|new-password/);
  await section.getByLabel("Upstream name", { exact: true }).fill("metrics");
  await section.getByLabel("Upstream URL", { exact: true }).fill("https://mcp.example.com/mcp");
  await value.fill(VALUE);
  await section.getByRole("button", { name: "Add upstream credential" }).click();
  await expect(section.getByTestId("orchestrator-upstream-metrics")).toContainText("Authorization: Bearer");
  await expect(value).toHaveValue("");
  expect(await page.content()).not.toContain(VALUE);

  await section.getByRole("button", { name: "Use upstream metrics for app" }).click();
  await expect(section.getByTestId("orchestrator-upstream-metrics")).toContainText("Used by: remote:github.com/acme-org/app");
  expect(await page.content()).not.toContain(VALUE);
});

test("a refused URL is explained and keeps what was typed", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "tokens");
  const section = page.getByTestId("settings-orchestrator-upstreams");
  await section.scrollIntoViewIfNeeded();
  await section.getByLabel("Upstream name", { exact: true }).fill("metrics");
  await section.getByLabel("Upstream URL", { exact: true }).fill("http://example.com/mcp");
  await section.getByLabel("Upstream value", { exact: true }).fill(VALUE);
  await section.getByRole("button", { name: "Add upstream credential" }).click();
  await expect(section.getByRole("alert")).toContainText("A URL is https");
  await expect(section.getByLabel("Upstream name", { exact: true })).toHaveValue("metrics");
});

test("the section stays inside the page at 300 px", async ({ page }) => {
  await page.setViewportSize({ width: 300, height: 800 });
  await signIn(page);
  await openSettings(page, "tokens");
  const dialog = await page.getByTestId("settings-panel-tokens").boundingBox();
  const section = page.getByTestId("settings-orchestrator-upstreams");
  await section.scrollIntoViewIfNeeded();
  const box = await section.boundingBox();
  expect(dialog).not.toBeNull();
  expect(box).not.toBeNull();
  expect(box!.x).toBeGreaterThanOrEqual(dialog!.x - 1);
  expect(box!.x + box!.width).toBeLessThanOrEqual(dialog!.x + dialog!.width + 1);
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});
