// #1729 T037 (US5, FR-021, SC-007): enrollment tokens in Settings → Daemons in a real browser, on the
// mock build (Chromium, Firefox, WebKit): create a token and see its secret once with the command, list
// and revoke it, enroll a daemon and see its certificate, a non-Owner sees no controls, and Polish.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

type Mock = Record<string, (...args: unknown[]) => void>;
const control = (page: Page, method: string, ...args: unknown[]) =>
  page.evaluate(
    ([m, a]) => {
      const call = (globalThis as unknown as { __micoldMock: Mock }).__micoldMock[m as string];
      if (!call) throw new Error(`the mock has no control ${String(m)}`);
      call(...(a as unknown[]));
    },
    [method, args] as const,
  );

test("creates a token, shows its secret once, then lists and revokes it", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("settings-open").click();
  const section = page.getByTestId("settings-enrollment");
  await section.scrollIntoViewIfNeeded();
  await section.getByRole("button", { name: "Create token" }).click();
  const dialog = page.getByTestId("enroll-token-dialog");
  await expect(dialog.getByTestId("enroll-token-secret-value")).toHaveText(/^mce_/);
  await expect(dialog.getByTestId("enroll-token-command-value")).toContainText("micold-daemon enroll --enroll-url https://");
  await expect(dialog).toContainText("shown only once");
  await dialog.getByRole("button", { name: "Copy Token" }).click();
  await expect(dialog.getByTestId("enroll-token-secret-status")).toBeVisible();
  await dialog.getByRole("button", { name: "Close", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(await page.content()).not.toContain("mce_mock");

  const row = section.getByTestId("enroll-token-tok1");
  await expect(row).toContainText("Pending");
  await row.getByRole("button", { name: "Revoke token tok1" }).click();
  await expect(row).toContainText("Revoked");
  await expect(row.getByRole("button", { name: /Revoke/ })).toHaveCount(0);
});

test("a redeemed token shows the daemon that used it, with its certificate", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("settings-open").click();
  const section = page.getByTestId("settings-enrollment");
  await section.getByRole("button", { name: "Create token" }).click();
  await page.getByTestId("enroll-token-dialog").getByRole("button", { name: "Close", exact: true }).click();
  await control(page, "enrollDaemon", "tok1", "d9");
  await expect(page.getByTestId("daemon-row-d9")).toBeVisible();
  await expect(page.getByTestId("daemon-cert-d9")).toContainText("Certificate valid until");
});

test("a user who is not the Owner sees no token controls", async ({ page }) => {
  await signIn(page);
  await control(page, "setOwner", false);
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-daemons")).toBeVisible();
  await expect(page.getByTestId("settings-enrollment")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Create token" })).toHaveCount(0);
});

test("the token flow is in Polish after the locale changes", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("locale-pl").click();
  await page.getByTestId("settings-open").click();
  const section = page.getByTestId("settings-enrollment");
  await expect(section).toContainText("Tokeny rejestracji");
  await section.getByRole("button", { name: "Utwórz token" }).click();
  const dialog = page.getByTestId("enroll-token-dialog");
  await expect(dialog).toContainText("Token rejestracji utworzony");
  await expect(dialog.getByRole("button", { name: "Kopiuj Token" })).toBeVisible();
  await dialog.getByRole("button", { name: "Zamknij", exact: true }).click();
  await expect(section.getByTestId("enroll-token-tok1")).toContainText("Oczekuje");
  await expect(page.getByTestId("daemon-cert-d1")).toContainText("Certyfikat ważny do");
});
