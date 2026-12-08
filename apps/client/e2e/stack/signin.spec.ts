// Provider sign-in end to end on the real stack with the fake identity provider (#1733 M3, T029;
// US2, SC-002, FR-004, FR-007, FR-022): the stack is `scripts/local-stack.sh` with
// MICOLD_LOCAL_IDP_PORT (see stackProcess.ts), process mode, GitHub and Google configured against
// `micold-fake-idp`. The page is the plain Playwright one, not `./fixtures`: no local access link is
// minted, so the only way in is the provider. Invites come from the orchestrator's test hook
// (`POST /invites`, T049). Who signs in is set at the fake before each click.
import { expect, test, type Page } from "@playwright/test";
import { startStack, STACK_CONTROL_PORT, STACK_IDP_PORT, STACK_WEB_PORT, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const IDP = `http://127.0.0.1:${STACK_IDP_PORT}`;
const CONTROL = `http://127.0.0.1:${STACK_CONTROL_PORT}`;

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, { idp: true });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

async function post(url: string, body: unknown): Promise<Response> {
  const reply = await fetch(url, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  expect(reply.ok, `${url}: ${reply.status}`).toBe(true);
  return reply;
}

/** Who signs in at the fake provider next. */
const asIdentity = (who: { id: number; login: string; sub: string; email: string }) => post(`${IDP}/_control/identity`, { ...who, email_verified: true });

/** An invite from the orchestrator's test hook: the token, shown once. */
async function invite(role = "viewer"): Promise<string> {
  return ((await (await post(`${CONTROL}/invites`, { role })).json()) as { token: string }).token;
}

/** Every access token the page's socket has sent, in order (the first frame of each connection). */
function sentTokens(page: Page): string[] {
  const tokens: string[] = [];
  page.on("websocket", (ws) =>
    ws.on("framesent", (frame) => {
      try {
        const parsed = JSON.parse(String(frame.payload)) as { type?: string; token?: string };
        if (parsed.type === "auth" && parsed.token) tokens.push(parsed.token);
      } catch {
        // not JSON
      }
    }),
  );
  return tokens;
}

/** Opens the sign-in page the way an unauthenticated visit to `route` lands there, carrying `inviteToken`. */
async function openSignIn(page: Page, route: string, inviteToken?: string): Promise<void> {
  await page.goto(`${WEB}${route}`);
  await expect(page).toHaveURL(/\/sign-in/);
  if (inviteToken) await page.goto(`${page.url()}${page.url().includes("?") ? "&" : "?"}invite=${encodeURIComponent(inviteToken)}`);
}

const ANN = { id: 4242, login: "ann", sub: "g-ann", email: "ann@example.test" };

test("offers the configured providers and no local sign-in", async ({ page }) => {
  await page.goto(`${WEB}/`);
  await expect(page.getByRole("button", { name: "Sign in with GitHub" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Sign in with Google" })).toBeVisible();
  await expect(page.getByRole("button")).toHaveCount(2);
  await expect(page.getByRole("button", { name: /Local orchestrator/ })).toHaveCount(0);
});

test("an invited GitHub identity lands signed in on the requested route, with no token in web storage", async ({ page }) => {
  const tokens = sentTokens(page);
  await asIdentity(ANN);
  await openSignIn(page, "/settings", await invite());
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  expect(new URL(page.url()).pathname).toBe("/settings");
  await expect.poll(() => tokens.length).toBeGreaterThan(0);
  const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]));
  for (const token of tokens) expect(stored).not.toContain(token);
  expect(page.url()).not.toContain(tokens[0]);
  // The provider's return and the invite are gone from the address, and so is what the trip kept.
  expect(page.url()).not.toMatch(/auth_code|invite=/);
  expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
});

test("a reload restores the session from the cookie", async ({ page }) => {
  const tokens = sentTokens(page);
  await asIdentity(ANN);
  await openSignIn(page, "/settings");
  await page.getByRole("button", { name: "Sign in with GitHub" }).click(); // ann exists now: no invite needed
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await page.reload();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  await expect(page.getByRole("button", { name: "Sign in with GitHub" })).toHaveCount(0);
  // A second token was issued for the reloaded page; neither is in storage.
  await expect.poll(() => tokens.length).toBeGreaterThan(1);
  const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]));
  for (const token of tokens) expect(stored).not.toContain(token);
});

test("an invited Google identity lands signed in on the requested route", async ({ page }) => {
  await asIdentity({ id: 9, login: "bo", sub: "g-bo", email: "bo@example.test" });
  await openSignIn(page, "/settings", await invite());
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  expect(new URL(page.url()).pathname).toBe("/settings");
});

test("an identity that was not invited sees the translated refusal and can try again", async ({ page }) => {
  await asIdentity({ id: 777, login: "eve", sub: "g-eve", email: "eve@example.test" });
  await openSignIn(page, "/");
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByText("GitHub signed you in, but this account has not been invited. Ask the owner of this Micold for an invite.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
  await expect(page.getByTestId("sidebar")).toHaveCount(0);
});

test("a cancelled sign-in shows the cancelled message with a retry that works", async ({ page }) => {
  await asIdentity(ANN);
  await openSignIn(page, "/settings");
  await post(`${IDP}/_control/next-error`, { error: "denied" });
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByText("The sign-in with GitHub was cancelled.")).toBeVisible();
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
});
