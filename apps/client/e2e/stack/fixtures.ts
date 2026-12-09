// The stack specs' `test`: every page signs in with a local access link of its own (#1733 T047).
// The orchestrator refuses every socket without a token, and a link is single use, so a shared
// token cannot serve two pages: each `page.goto` of the stack's web origin mints a fresh link with
// `micold-daemon orchestrator auth local-link --data-dir $MICOLD_STACK_DATA_DIR` and opens the page
// with `?link=<token>`. The client redeems it at `/auth/local` (credentials included, a cross-origin
// call from 8731 to 8730 that exercises the CORS headers) and drops it from the URL. No token lives
// in Node global setup.
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { expect, test as base, type Page } from "@playwright/test";
import { STACK_CONTROL_PORT, STACK_IDP_PORT } from "./stackProcess";

export { expect };

/** The daemon binary and the data directory `scripts/local-stack.sh` exports (`startStack` sets the latter). */
function mintLink(): string {
  const daemon = process.env.MICOLD_LOCAL_DAEMON_BIN;
  const dataDir = process.env.MICOLD_STACK_DATA_DIR;
  if (!daemon || !dataDir) throw new Error("MICOLD_LOCAL_DAEMON_BIN and MICOLD_STACK_DATA_DIR are not set: start the stack with startStack()");
  // CI and mise may pass a path relative to the repository; Playwright runs in apps/client.
  return execFileSync(resolve(__dirname, "../../../..", daemon), ["orchestrator", "auth", "local-link", "--data-dir", dataDir], { encoding: "utf8" }).trim();
}

/** `url` with a fresh `?link=` when it is the stack's web origin and carries none. */
export function withLink(url: string, webPort: number, mint: () => string = mintLink): string {
  const parsed = new URL(url);
  const isStack = (parsed.hostname === "127.0.0.1" || parsed.hostname === "localhost") && Number(parsed.port) === webPort;
  if (!isStack || parsed.searchParams.has("link")) return url;
  parsed.searchParams.set("link", mint());
  return parsed.toString();
}

export const test = base.extend({
  page: async ({ page }, use) => {
    const goto = page.goto.bind(page);
    const webPort = Number(process.env.MICOLD_LOCAL_WEB_PORT ?? 8731);
    page.goto = ((url: string, options?: Parameters<typeof goto>[1]) => goto(withLink(url, webPort), options)) as typeof page.goto;
    await use(page);
  },
});

/**
 * Takes the local sign-in on the page `page.goto` opened: the button when the page asks for one, nothing
 * when a refresh cookie of this browser context (an earlier page, a reload) has already signed it in (#1733 M3).
 */
export async function chooseLocalSignIn(page: Page): Promise<void> {
  const local = page.getByRole("button", { name: /Local orchestrator/ });
  await expect(local.or(page.getByTestId("sidebar"))).toBeVisible();
  if (await local.isVisible()) await local.click();
}

const IDP = `http://127.0.0.1:${STACK_IDP_PORT}`;
const CONTROL = `http://127.0.0.1:${STACK_CONTROL_PORT}`;

/** POSTs `body` as JSON (a string as it is) and expects a 2xx. */
export async function post(url: string, body: unknown): Promise<Response> {
  const text = typeof body === "string" ? body : JSON.stringify(body);
  const reply = await fetch(url, { method: "POST", headers: { "content-type": "application/json" }, body: text });
  expect(reply.ok, `${url}: ${reply.status}`).toBe(true);
  return reply;
}

/** Who signs in at the fake provider next (`idp: true` stacks, #1733 M3). */
export const asIdentity = (who: { id: number; login: string; sub: string; email: string }) => post(`${IDP}/_control/identity`, { ...who, email_verified: true });

/** An invite from the orchestrator's test hook: the token, shown once. */
export async function invite(role = "viewer"): Promise<string> {
  return ((await (await post(`${CONTROL}/invites`, { role })).json()) as { token: string }).token;
}

/** Sets user `userId`'s role through the test hook, which stores it and publishes the change (#1736 R7). */
export async function setRole(userId: string, role: "owner" | "operator" | "viewer"): Promise<void> {
  await post(`${CONTROL}/users/${encodeURIComponent(userId)}/role`, role);
}
