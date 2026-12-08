// A daemon enrolls through the web client on the real stack (#1729 T038, US5, SC-001, SC-007): an Owner
// creates a token in Settings → Daemons, runs the command the dialog shows (`micold-daemon enroll`)
// against the orchestrator's enrollment endpoint, starts the daemon with the certificate it wrote, and
// the daemon is in the Daemons list within 10 s, with its token shown as used and a valid certificate.
// The stack is `scripts/local-stack.sh` with MICOLD_LOCAL_ENROLL_PORT (see stackProcess.ts), process
// mode, so the same flow runs on kind through `mise run local-stack` by hand; CI runs this one.
import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { openSettings } from "../helpers";
import { STACK_LINK_PORT, STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

let stack: Stack;
let work: string;
let enrolled: ChildProcess | undefined;

test.beforeAll(async () => {
  stack = await startStack(undefined, { enroll: true });
  work = mkdtempSync(join(tmpdir(), "micold-e2e-enroll-"));
});
test.afterAll(async () => {
  enrolled?.kill("SIGTERM");
  await stack?.stop({ removeDir: true });
  rmSync(work, { recursive: true, force: true });
});

async function signIn(page: Page): Promise<void> {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await page.getByRole("button", { name: /Local orchestrator/ }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible();
}

test("a new daemon enrolls with a token from Settings and appears in the list within 10 s", async ({ page }) => {
  const bin = process.env.MICOLD_LOCAL_DAEMON_BIN;
  if (!bin) throw new Error("MICOLD_LOCAL_DAEMON_BIN is not set: run `mise run client-e2e-stack`");
  await signIn(page);
  await openSettings(page, "daemons");
  const section = page.getByTestId("settings-enrollment");
  await section.scrollIntoViewIfNeeded();
  await section.getByRole("button", { name: "Create token" }).click();
  const dialog = page.getByTestId("enroll-token-dialog");
  const secret = (await dialog.getByTestId("enroll-token-secret-value").innerText()).trim();
  const command = (await dialog.getByTestId("enroll-token-command-value").innerText()).trim();
  expect(secret).toMatch(/^mce_/);
  await dialog.getByRole("button", { name: "Close", exact: true }).click();

  // The command the dialog shows, with the token in a file only this user reads.
  const tokenFile = join(work, "enroll.token");
  writeFileSync(tokenFile, secret, { mode: 0o600 });
  chmodSync(tokenFile, 0o600);
  const argv = command.replace("~/enroll.token", tokenFile).split(/\s+/);
  expect(argv.slice(0, 2)).toEqual(["micold-daemon", "enroll"]);
  const started = Date.now();
  const run = spawnSync(bin, [...argv.slice(1), "--out-dir", work], { encoding: "utf8" });
  expect(run.status, run.stderr).toBe(0);
  const id = /enrolled as daemon id (\S+?);/i.exec(run.stdout)?.[1];
  expect(id, run.stdout).toBeTruthy();

  const config = join(work, "daemon.toml");
  writeFileSync(
    config,
    [
      "schema = 1",
      "",
      "[daemon]",
      'name = "enrolled-box"',
      // The certificate names the daemon: an announced id that differs is refused (FR-016).
      `id = "${id}"`,
      'kind = "host"',
      `data_dir = '${join(work, "data")}'`,
      "",
      "[orchestrator]",
      `url = "https://127.0.0.1:${STACK_LINK_PORT}"`,
      `ca_file = '${join(work, "ca.crt")}'`,
      `cert_file = '${join(work, "daemon.crt")}'`,
      `key_file = '${join(work, "daemon.key")}'`,
      "",
    ].join("\n"),
  );
  enrolled = spawn(bin, ["--config", config], { stdio: "ignore", env: { ...process.env, XDG_RUNTIME_DIR: work } });

  const row = page.getByTestId(`daemon-row-${id}`);
  try {
    await expect(row).toBeVisible({ timeout: 10_000 });
  } catch (error) {
    throw new Error(`the enrolled daemon is not in the list; its exit code is ${enrolled?.exitCode}; its log:\n${spawnSync("sh", ["-c", `tail -n 20 '${work}'/data/micold-daemon.log`], { encoding: "utf8" }).stdout}`, { cause: error });
  }
  expect(Date.now() - started).toBeLessThan(10_000);
  await expect(page.getByTestId(`daemon-status-${id}`)).toHaveText("Online");
  await expect(page.getByTestId(`daemon-cert-${id}`)).toContainText("Certificate valid until");
  await expect(section.getByTestId(/^enroll-token-/).first()).toContainText(`used by ${id}`);
});
