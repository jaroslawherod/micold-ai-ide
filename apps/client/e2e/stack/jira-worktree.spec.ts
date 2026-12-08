// A worktree from a Jira ticket, driven through the real web flow against the real stack and a fake
// Jira site (#2126 M8 follow-up): the Jira settings are saved where the web client keeps them (the
// daemon's Jira switch and token, the project's site, key and email in the orchestrator's registry),
// and the New worktree dialog then lists the site's tickets and creates a worktree from one, with no
// other worktree made first. The fake site answers only to the saved email and token.
import { execFileSync } from "node:child_process";
import { createServer, type Server } from "node:http";
import { mkdtempSync, rmSync } from "node:fs";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { expect, test, chooseLocalSignIn } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const EMAIL = "ada@acme.test";
const TOKEN = "jira-secret-token";
const IDENTITY = "remote:github.com/acme-org/app";

let stack: Stack;
let root: string;
let repo: string;
let jira: Server;
let site: string;
const reads: { auth: string | undefined; jql: string }[] = [];

/** One open ticket, in the shape of Jira Cloud's `POST /rest/api/3/search/jql`. */
const TICKET = {
  key: "ABC-7",
  fields: {
    summary: "Login fails on an empty password",
    labels: [],
    updated: "2026-12-01T10:00:00.000+0000",
    issuetype: { name: "Bug" },
    reporter: { displayName: "Ada" },
    status: { name: "To Do", statusCategory: { key: "new" } },
  },
};

test.beforeAll(async () => {
  // The fake Jira site: a loopback `http` origin, which a development daemon accepts as a site.
  jira = createServer((req, res) => {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      const auth = req.headers.authorization;
      reads.push({ auth, jql: (JSON.parse(body || "{}") as { jql?: string }).jql ?? "" });
      const ok = req.method === "POST" && req.url === "/rest/api/3/search/jql" && auth === `Basic ${Buffer.from(`${EMAIL}:${TOKEN}`).toString("base64")}`;
      res.writeHead(ok ? 200 : 401, { "Content-Type": "application/json" });
      res.end(JSON.stringify(ok ? { issues: [TICKET], isLast: true } : { errorMessages: ["unauthorized"] }));
    });
  });
  await new Promise<void>((done) => jira.listen(0, "127.0.0.1", done));
  site = `http://127.0.0.1:${(jira.address() as AddressInfo).port}`;
  stack = await startStack();
  // A repository named `app` with one commit and the remote that gives it the registry identity.
  root = mkdtempSync(join(tmpdir(), "micold-e2e-jira-"));
  repo = join(root, "app");
  execFileSync("git", ["init", "-q", "-b", "main", repo]);
  const inRepo = (...args: string[]) => execFileSync("git", ["-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", ...args], { cwd: repo });
  inRepo("commit", "-q", "--allow-empty", "-m", "start");
  inRepo("remote", "add", "origin", "https://github.com/acme-org/app.git");
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
  await new Promise((done) => jira?.close(done));
  if (root) rmSync(root, { recursive: true, force: true });
});

async function openSettings(page: Page, section: string): Promise<void> {
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await page.getByTestId(`settings-section-${section}`).click();
  await expect(page.getByTestId(`settings-body-${section}`)).toBeVisible();
}

test("saves Jira settings in the web client, then creates a worktree from a Jira ticket", async ({ page }) => {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await chooseLocalSignIn(page);
  await expect(page.getByTestId("add-project-action")).toBeVisible({ timeout: 60_000 });
  await page.getByTestId("add-project-action").click();
  await page.getByTestId("add-project-dialog").getByRole("radio", { name: "Path on the daemon" }).click();
  await page.getByTestId("add-project-path").fill(repo);
  await page.getByTestId("add-project-dialog").getByRole("button", { name: "Add" }).click();
  await expect(page.getByTestId("project-header").filter({ hasText: "app" })).toBeVisible({ timeout: 70_000 });

  // The daemon's side: Jira on, and the project's API token stored on the daemon's machine.
  await openSettings(page, "integrations");
  const jiraSwitch = page.getByRole("switch", { name: "Jira" }).first();
  if ((await jiraSwitch.getAttribute("aria-checked")) !== "true") await jiraSwitch.click();
  await page.getByLabel("Jira API token for app", { exact: true }).fill(TOKEN);
  await page.getByRole("button", { name: "Save Jira token for app" }).click();
  await expect(page.getByRole("button", { name: "Remove Jira token for app" })).toBeEnabled({ timeout: 20_000 });

  // The orchestrator's side: the project's site, key and email, saved in its registry.
  await openSettings(page, "tokens");
  await page.getByLabel("Project identity", { exact: true }).fill(IDENTITY);
  await page.getByTestId("settings-orchestrator-projects").getByRole("button", { name: "Add project", exact: true }).click();
  const editor = page.getByTestId(`project-settings-${IDENTITY}`);
  await editor.scrollIntoViewIfNeeded();
  await editor.getByLabel("Jira site of app", { exact: true }).fill(site);
  await editor.getByLabel("Jira project key of app", { exact: true }).fill("ABC");
  await editor.getByLabel("Jira account email for app", { exact: true }).fill(EMAIL);
  const save = editor.getByRole("button", { name: "Save configuration of app" });
  await save.click();
  await expect(save).toBeDisabled();

  // Back to the sidebar: the ticket list is read with the settings just saved, and a worktree is made from it.
  while (new URL(page.url()).pathname.startsWith("/settings")) await page.goBack();
  await page.getByRole("button", { name: "New worktree in app" }).click();
  await page.getByRole("radio", { name: "From a Jira ticket" }).click();
  const dialog = page.getByTestId("new-worktree-dialog");
  await expect(dialog.getByRole("radio", { name: "ABC-7 Login fails on an empty password" })).toBeVisible({ timeout: 40_000 });
  await dialog.getByRole("radio", { name: "ABC-7 Login fails on an empty password" }).click();
  await expect(page.getByTestId("worktree-branch-name")).toHaveValue("fix/abc-7_login-fails-on-an-empty-password");
  await dialog.getByRole("button", { name: "Create" }).click();
  const session = page.getByTestId("new-session-dialog");
  await expect(session).toBeVisible({ timeout: 120_000 });
  await expect(session.getByRole("radio", { name: /abc-7/ })).toBeVisible({ timeout: 30_000 });

  // The worktree exists on disk, and the fake site was asked in the project's key with the saved credentials.
  expect(execFileSync("git", ["worktree", "list", "--porcelain"], { cwd: repo, encoding: "utf8" })).toContain("fix/abc-7_login-fails-on-an-empty-password");
  expect(reads.length).toBeGreaterThan(0);
  expect(reads.every((r) => r.jql.includes('project = "ABC"'))).toBe(true);
});
