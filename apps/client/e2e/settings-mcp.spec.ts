// #2277 M4 T040 (US5, FR-019 to FR-023, SC-007): a project's MCP servers in a real browser on the
// mock build: add a server with a token through a password field that is empty after saving, pick
// one the orchestrator already has, replace and remove, and see the refusal texts. A planted marker
// value is searched in the page text, localStorage, sessionStorage and cookies after each save.
// Runs in chromium, firefox and webkit.
import { expect, test, type Page } from "@playwright/test";
import { openSettings, signIn } from "./helpers";

const APP = "remote:github.com/acme-org/app";
const MARKER = "mcp_MARKER_e2e_5d1c";

async function expectNoMarker(page: Page) {
  const found = await page.evaluate((marker) => {
    const storage = (s: Storage) => Array.from({ length: s.length }, (_, i) => `${s.key(i)}=${s.getItem(s.key(i)!)}`).join("\n");
    const inputs = Array.from(document.querySelectorAll("input, textarea"), (el) => (el as HTMLInputElement).value).join("\n");
    return [document.body.innerText, inputs, storage(localStorage), storage(sessionStorage), document.cookie].filter((text) => text.includes(marker)).length;
  }, MARKER);
  expect(found).toBe(0);
  expect(await page.content()).not.toContain(MARKER);
  expect((await page.context().cookies()).some((c) => c.value.includes(MARKER))).toBe(false);
}

async function openGroup(page: Page) {
  await signIn(page);
  await openSettings(page, "projects");
  const group = page.getByTestId(`project-group-mcp-${APP}`);
  await group.scrollIntoViewIfNeeded();
  await expect(group.getByRole("heading", { name: "MCP servers" })).toBeVisible();
  return group;
}

async function add(page: Page, name: string, url: string) {
  const group = page.getByTestId(`project-group-mcp-${APP}`);
  await group.getByLabel("MCP server name for app", { exact: true }).fill(name);
  await group.getByLabel("MCP server address for app", { exact: true }).fill(url);
  await group.getByLabel("MCP server token for app", { exact: true }).fill(MARKER);
  await group.getByRole("button", { name: "Add MCP server to app" }).click();
}

test("a project's MCP server is added with a write-only token, replaced and removed", async ({ page }) => {
  const group = await openGroup(page);
  const token = group.getByLabel("MCP server token for app", { exact: true });
  await expect(token).toHaveAttribute("type", "password");
  await expect(token).toHaveAttribute("autocomplete", /off|new-password/);
  await add(page, "docs", "https://mcp.example.com/docs");
  await expect(page.getByTestId(`project-mcp-${APP}-docs`)).toContainText("token saved");
  await expect(token).toHaveValue("");
  await expectNoMarker(page);

  await group.getByRole("button", { name: "Replace token of docs for app" }).click();
  await group.getByLabel("New token for docs", { exact: true }).fill(MARKER);
  await group.getByRole("button", { name: "Save token of docs" }).click();
  await expect(group.getByLabel("New token for docs", { exact: true })).toHaveCount(0);
  await expectNoMarker(page);

  await group.getByRole("button", { name: "Remove MCP server docs from app" }).click();
  await expect(page.getByTestId(`project-mcp-${APP}-docs`)).toHaveCount(0);
  await expect(group.getByText("No MCP servers yet.")).toBeVisible();
});

test("a project picks an MCP server the orchestrator already has", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "tokens");
  const upstreams = page.getByTestId("settings-orchestrator-upstreams");
  await upstreams.scrollIntoViewIfNeeded();
  await upstreams.getByLabel("Upstream name", { exact: true }).fill("search");
  await upstreams.getByLabel("Upstream URL", { exact: true }).fill("https://search.example.com/mcp");
  await upstreams.getByLabel("Upstream value", { exact: true }).fill(MARKER);
  await upstreams.getByRole("button", { name: "Add upstream credential" }).click();
  await expect(upstreams.getByTestId("orchestrator-upstream-search")).toBeVisible();

  // Back home and in again: the project card reads the credentials it can pick when it opens.
  for (let i = 0; i < 5 && new URL(page.url()).pathname.startsWith("/settings"); i++) await page.goBack();
  expect(new URL(page.url()).pathname.startsWith("/settings")).toBe(false);
  await openSettings(page, "projects");
  const group = page.getByTestId(`project-group-mcp-${APP}`);
  await group.scrollIntoViewIfNeeded();
  await group.getByRole("button", { name: "Use MCP server search for app" }).click();
  await expect(page.getByTestId(`project-mcp-${APP}-search`)).toContainText("token saved");
  await expectNoMarker(page);
});

test("an invalid address and a name taken orchestrator-wide are refused with a message", async ({ page }) => {
  const group = await openGroup(page);
  await add(page, "docs", "ftp://mcp.example.com/docs");
  await expect(page.getByTestId(`project-group-mcp-failure-${APP}`)).toContainText("A URL is https");
  await expect(page.getByTestId(`project-mcp-${APP}-docs`)).toHaveCount(0);

  await add(page, "docs", "https://mcp.example.com/docs");
  await expect(page.getByTestId(`project-mcp-${APP}-docs`)).toBeVisible();
  await group.getByRole("button", { name: "Remove MCP server docs from app" }).click();
  await add(page, "docs", "https://mcp.example.com/docs");
  await expect(page.getByTestId(`project-mcp-${APP}-docs`)).toBeVisible();
  // A second server of the same name: taken orchestrator-wide.
  await add(page, "docs", "https://other.example.com/mcp");
  await expect(page.getByTestId(`project-group-mcp-failure-${APP}`)).toContainText("unique orchestrator-wide");
});
