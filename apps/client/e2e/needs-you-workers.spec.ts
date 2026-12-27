// 3075 (2174 FR-002): a coordinator's workers are not the user's work. Of a stopped, a finished and a
// waiting worker, all flagged by the daemon, only the waiting one is counted and listed as needing you.
import { expect, test, type Page } from "@playwright/test";
import { openAllSessions, pushChange, signInToDesk } from "./helpers";

const WORKERS = [
  { unit: "gone", row: "stopped", state: "stopped" },
  { unit: "done", row: "done", state: "waiting" },
  { unit: "asks", row: "waiting_on_user", state: "waiting" },
] as const;

/** A worker's row first, then its session in a worktree of the mock. */
async function pushWorker(page: Page, w: (typeof WORKERS)[number]): Promise<void> {
  await pushChange(page, {
    kind: "upsert",
    entity: { type: "child", value: { unit: w.unit, coordinator: "coord-1", session: `${w.unit}-s`, project: "p1", workspace: ["app"], state: w.row, last_activity: 1_700_000_000, prs: [], ready_to_close: false } },
  });
  await pushChange(page, {
    kind: "upsert",
    entity: { type: "session", value: { id: `${w.unit}-s`, locationId: "d1-p1-l2", name: `worker ${w.unit}`, kind: "structured", state: w.state, attention: true } },
  });
}

test("only the worker that waits for you is counted and listed as needing you", async ({ page }) => {
  await signInToDesk(page);
  const entry = page.getByTestId("all-sessions-entry");
  const waiting = async () => Number(/(\d+) waits? for you/.exec((await entry.getAttribute("aria-label")) ?? "")?.[1] ?? 0);
  await expect(entry).toBeVisible();
  const before = await waiting();
  for (const w of WORKERS) await pushWorker(page, w);
  await expect.poll(waiting).toBe(before + 1);

  await openAllSessions(page);
  const filter = page.getByTestId("session-filter-needs-you");
  await expect(filter).toHaveText(`Needs you ${before + 1}`);
  await expect(page.getByTestId("need-you-jump")).toHaveText(`Need you: ${before + 1}`);
  const line = (unit: string, state: string) => page.getByLabel(`Open worker ${unit}, ${state}`);
  await expect(line("asks", "Waiting for you")).toBeVisible();
  await expect(line("done", "Idle")).toBeVisible();
  await expect(line("gone", "Stopped")).toBeVisible();

  // The filter lists what it counts.
  await filter.click();
  await expect(line("asks", "Waiting for you")).toBeVisible();
  await expect(line("done", "Idle")).toHaveCount(0);
  await expect(line("gone", "Stopped")).toHaveCount(0);
});
