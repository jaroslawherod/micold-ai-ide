// Terminal extras (#2061 M5g2, T154): a URL in terminal output opens in a new tab without an opener,
// and two terminal sessions show side by side, the open one active; clicking into the other opens it.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

const title = (page: Page) => page.getByTestId("session-title");
// The mock's second session of a location is a terminal session (fixture.ts).
const openTerminal = (page: Page, nth = 1) => page.getByTestId("session-row").nth(nth).click();

test("a URL in terminal output opens in a new tab, without an opener", async ({ page }) => {
  await page.addInitScript(() => {
    const opened: unknown[][] = [];
    (window as unknown as { opened: unknown[][] }).opened = opened;
    window.open = (...args: unknown[]) => {
      opened.push(args);
      return null;
    };
  });
  await signIn(page);
  await openTerminal(page);
  const url = "https://example.com/m5g2";
  // The mock echoes what is typed.
  await page.locator(".xterm:visible").click();
  await page.keyboard.type(`${url} `);
  const rows = page.locator(".xterm:visible .xterm-rows");
  await expect(rows).toContainText(url);
  // The middle of the URL's text on screen.
  const at = await rows.evaluate((el, u) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const i = node.textContent?.indexOf(u) ?? -1;
      if (i < 0) continue;
      const range = document.createRange();
      range.setStart(node, i + 5);
      range.setEnd(node, i + 6);
      const r = range.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    }
    return null;
  }, url);
  expect(at).not.toBeNull();
  await page.mouse.move(at!.x, at!.y);
  await page.mouse.move(at!.x + 2, at!.y);
  await expect
    .poll(async () => {
      await page.mouse.click(at!.x + 2, at!.y);
      return page.evaluate(() => (window as unknown as { opened: unknown[][] }).opened);
    })
    .toContainEqual([url, "_blank", "noopener,noreferrer"]);
});

test("two terminal sessions side by side: the open one active, a click into the other opens it", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  const first = (await title(page).textContent()) ?? "";
  await page.getByTestId("terminal-split-open").click();
  await page.getByTestId("terminal-split-choice").first().click();
  const panes = page.locator('[data-testid="terminal-pane"]:visible');
  await expect(panes).toHaveCount(2);
  await expect(page.getByTestId("terminal-pane-active")).toContainText(first);

  const other = panes.filter({ has: page.getByTestId("terminal-pane-activate") });
  await other.locator(".xterm").click();
  await expect(title(page)).not.toHaveText(first);
  await expect(panes).toHaveCount(2);
  const second = (await title(page).textContent()) ?? "";
  await expect(page.getByTestId("terminal-pane-active")).toContainText(second);

  // Back returns to the first, still side by side.
  await page.goBack();
  await expect(title(page)).toHaveText(first);
  await expect(panes).toHaveCount(2);

  await page.getByTestId("terminal-split-close").click();
  await expect(panes).toHaveCount(1);
  await expect(page.getByTestId("terminal-split-open")).toBeVisible();
});
