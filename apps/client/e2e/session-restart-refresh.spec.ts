// #2630 E1 (US2, FR-007, SC-002), the web client half, on the mock build: a session keeps running while
// an upstream is mapped in Settings, Tokens; its menu then offers "Restart and refresh configuration",
// fully visible, and choosing it leaves the session open with its earlier message. The mock's
// `restartSession` has no daemon behind it, so the MCP config naming `micold-<name>` is proved by
// `crates/micold-e2e/tests/tokens/restart_refresh.rs` (kind) and the daemon's ws_session_token.rs.
// The second test (T021, quickstart B step 5): the mock has no credential relay, so its `restartSession`
// answers a project with upstreams mapped with the relay-unavailable notice.
// Runs in chromium, firefox and webkit.
import { expect, test, type Page } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

// Maps the upstream `docs` to the app project in Settings, Tokens, while a session runs.
async function mapDocsUpstream(page: Page) {
  await openSettings(page, "tokens");
  const section = page.getByTestId("settings-orchestrator-upstreams");
  await section.scrollIntoViewIfNeeded();
  await section.getByLabel("Upstream name", { exact: true }).fill("docs");
  await section.getByLabel("Upstream URL", { exact: true }).fill("https://mcp.example.com/mcp");
  await section.getByLabel("Upstream value", { exact: true }).fill("upstream_E2E_SECRET");
  await section.getByRole("button", { name: "Add upstream credential" }).click();
  await section.getByRole("button", { name: "Use upstream docs for app" }).click();
  await expect(section.getByTestId("orchestrator-upstream-docs")).toContainText("Used by: remote:github.com/acme-org/app");
}

test("an upstream mapped while a session runs, then Restart and refresh configuration: history kept, menu item fully visible", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByLabel("Prompt", { exact: true }).fill("earlier message");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const transcript = page.getByTestId("transcript-view");
  await expect(transcript).toContainText("Echo: earlier message");

  await mapDocsUpstream(page);

  // Back to the same session (history navigation: a reload would reset the mock); its menu offers the restart whole.
  while (new URL(page.url()).pathname.startsWith("/settings")) await page.goBack();
  await expect(transcript).toContainText("Echo: earlier message");
  await page.getByTestId("session-menu").click();
  const item = page.getByTestId("restart-session-action");
  await expect(item).toBeVisible();
  await expect(item).toContainText("Restart and refresh configuration");
  await expect(item).toBeInViewport({ ratio: 1 });
  await item.click();

  await expect(page.getByTestId("session-restart-failure")).toHaveCount(0);
  await expect(transcript).toContainText("Echo: earlier message");
});

test("a restart with refresh whose relay is unavailable shows the notice naming the upstream, no value, unclipped", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await mapDocsUpstream(page);
  while (new URL(page.url()).pathname.startsWith("/settings")) await page.goBack();
  await page.getByTestId("session-menu").click();
  await page.getByTestId("restart-session-action").click();

  const notice = page.getByTestId("session-binding-notice");
  await expect(notice).toBeVisible();
  await expect(notice).toContainText("relay is unavailable");
  await expect(notice).toContainText("docs");
  await expect(notice).not.toContainText("upstream_E2E_SECRET");
  await expect(notice).toBeInViewport({ ratio: 1 });

  // It sits under the header without overlapping it, and the menu item is still fully visible.
  const header = await page.getByTestId("session-header").boundingBox();
  const line = await notice.boundingBox();
  expect(line!.y).toBeGreaterThanOrEqual(header!.y + header!.height - 1);
  expect(await notice.evaluate((el) => el.scrollWidth <= el.clientWidth + 1 && el.scrollHeight <= el.clientHeight + 1)).toBe(true);
  await page.getByTestId("session-menu").click();
  await expect(page.getByTestId("restart-session-action")).toBeInViewport({ ratio: 1 });
});
