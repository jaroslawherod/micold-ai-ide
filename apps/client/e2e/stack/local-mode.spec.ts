// #1951 US1: the orchestrator alone serves the client and signs a person in (`--serve-web`). It runs
// on a port of its own with the web export built without `EXPO_PUBLIC_ORCHESTRATOR_URL`
// (`MICOLD_LOCAL_WEB_DIR_LOCAL`, `mise run client-e2e-stack`), on Chromium, Firefox and WebKit.
import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { expect, test } from "@playwright/test";

const ROOT = resolve(__dirname, "../../../..");
const PORT = Number(process.env.MICOLD_LOCAL_MODE_PORT ?? 8737);
const ORIGIN = `http://127.0.0.1:${PORT}`;

function need(name: string): string {
  const v = process.env[name];
  if (!v) throw new Error(`${name} is not set: run \`mise run client-e2e-stack\``);
  return resolve(ROOT, v);
}

let dir: string;
let child: ChildProcess;
let output = "";

test.describe.configure({ mode: "serial" });

test.beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), "micold-e2e-local-mode-"));
  child = spawn(need("MICOLD_LOCAL_DAEMON_BIN"), ["orchestrator", "--serve-web", "--web-dir", need("MICOLD_LOCAL_WEB_DIR_LOCAL"), "--api-addr", `127.0.0.1:${PORT}`, "--data-dir", join(dir, "data")], {
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, HOME: dir, XDG_RUNTIME_DIR: join(dir, "run") },
  });
  child.stdout?.on("data", (d) => (output += d));
  child.stderr?.on("data", (d) => (output += d));
  const deadline = Date.now() + 60_000;
  while (!output.includes("local mode ready")) {
    if (child.exitCode !== null || Date.now() > deadline) throw new Error(`local mode did not start:\n${output}`);
    await new Promise((r) => setTimeout(r, 200));
  }
});

test.afterAll(() => {
  child?.kill("SIGTERM");
  if (dir) rmSync(dir, { recursive: true, force: true });
});

/** A fresh sign-in link for the running orchestrator's store. */
function mintLink(): string {
  const url = execFileSync(need("MICOLD_LOCAL_DAEMON_BIN"), ["orchestrator", "auth", "local-link", "--data-dir", join(dir, "data")], { encoding: "utf8" }).trim();
  return new URL(url).searchParams.get("link") ?? url;
}

test("a fresh link opens the home view with no link in the address bar, and a reload keeps the session", async ({ page }) => {
  const origins = new Set<string>();
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.protocol === "http:" || url.protocol === "ws:") origins.add(url.origin.replace(/^ws:/, "http:"));
  });
  await page.goto(`${ORIGIN}/?link=${encodeURIComponent(mintLink())}`);
  await page.getByRole("button", { name: "Sign in with Local orchestrator" }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible();
  expect(page.url()).not.toContain("link=");
  await page.reload();
  await expect(page.getByTestId("sidebar")).toBeVisible();
  expect([...origins]).toEqual([ORIGIN]);
});
