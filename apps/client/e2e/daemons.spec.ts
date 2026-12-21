// Daemon connections against the mock (#2061 M5g3a): Settings › Daemons lists the daemons with their
// details, reconnect takes one offline and back, and forget is for a daemon that is not linked.
import { expect, test } from "@playwright/test";
import { openSettings, pushChange, signIn, startInLocale } from "./helpers";

test("lists the daemons, reconnects one and forgets an offline one", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "daemons");
  const daemons = page.getByTestId("settings-daemons");
  await expect(daemons.getByTestId("daemon-row-d1")).toContainText("kubernetes · protocol");
  await expect(daemons.getByTestId("daemon-row-d1").getByRole("button", { name: "Forget" })).toBeDisabled();

  await daemons.getByTestId("daemon-row-d1").getByRole("button", { name: "Reconnect" }).click();
  await expect(page.getByTestId("daemon-status-d1")).toHaveText("Offline");
  await expect(page.getByTestId("daemon-status-d1")).toHaveText("Online");

  await pushChange(page, { kind: "daemon-status", daemonId: "d2", status: "offline" });
  const row = daemons.getByTestId("daemon-row-d2");
  await row.getByRole("button", { name: "Forget" }).click();
  await expect(row).toContainText("Forget build-box?");
  await row.getByRole("button", { name: "Forget daemon" }).click();
  await expect(row).toHaveCount(0);
  await expect(daemons.getByTestId("daemon-row-d1")).toBeVisible();
});

test("the daemons are in Polish after the locale changes", async ({ page }) => {
  await startInLocale(page, "pl");
  await signIn(page);
  await openSettings(page, "daemons");
  await expect(page.getByTestId("settings-body-daemons")).toContainText("Demony");
  await expect(page.getByTestId("daemon-row-d1").getByRole("button", { name: "Połącz ponownie" })).toBeVisible();
});
