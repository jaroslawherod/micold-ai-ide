// Terminal extras (#2061 M5g2, T154): a URL in terminal output opens in a new tab without an opener,
// and two terminal sessions show side by side, the open one active; clicking into the other opens it.
// 2174 T026 (US8 scenarios 4-5): a placeholder until the first output, and Paste in the bar's menu.
import { expect, test, type Page } from "@playwright/test";
import { pushChange, signIn } from "./helpers";

const title = (page: Page) => page.getByTestId("session-title");
// The mock's second session of a location is a terminal session (fixture.ts).
const openTerminal = (page: Page, nth = 1) => page.getByTestId("session-row").nth(nth).click();

test("a URL in terminal output opens in a new tab, without an opener", async ({ page, context }) => {
  const url = "https://example.com/m5g2";
  // The tab opened is a real one; its page is served here, not fetched.
  await context.route(url, (route) => route.fulfill({ contentType: "text/html", body: "<p>m5g2</p>" }));
  const popups: Page[] = [];
  page.on("popup", (p) => popups.push(p));
  await signIn(page);
  await openTerminal(page);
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
  // The addon links the URL once the pointer has rested on it: click until a tab opens.
  await expect
    .poll(async () => {
      if (popups.length === 0) await page.mouse.click(at!.x + 2, at!.y);
      return popups.length;
    })
    .toBeGreaterThan(0);
  const tab = popups[0]!;
  await tab.waitForLoadState();
  expect(tab.url()).toBe(url);
  expect(await tab.evaluate(() => window.opener)).toBeNull();
});

test("two terminal sessions side by side: the open one active, a click into the other opens it", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  const first = (await title(page).textContent()) ?? "";
  // Side by side and Paste are in the bar's menu (3069 FR-008).
  await page.getByTestId("session-menu").click();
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
  // The pane clicked into, still shown beside, no longer takes the keys (review A F1).
  expect(await page.evaluate(() => !!document.activeElement?.closest(".xterm"))).toBe(false);

  await page.getByTestId("session-menu").click();
  await page.getByTestId("terminal-split-close").click();
  await expect(panes).toHaveCount(1);
  await page.getByTestId("session-menu").click();
  await expect(page.getByTestId("terminal-split-open")).toBeVisible();
});

test("a new terminal shows a placeholder until its first output, and Paste in the header row", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  // The mock opens at once with no output: the placeholder says so until something is typed.
  const placeholder = page.locator('[data-testid="terminal-placeholder"]:visible');
  await expect(placeholder).toHaveText("No output yet");
  await expect(page.getByTestId("terminal-frame").first()).toBeVisible();
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("echo hi");
  await expect(page.locator(".xterm:visible .xterm-rows")).toContainText("echo hi");
  await expect(placeholder).toHaveCount(0);

  await page.getByTestId("session-menu").click();
  await expect(page.getByTestId("terminal-paste")).toHaveText(/Paste/);
});

// #2198 M2: a terminal survives switching sessions (FR-005), no terminal text draws above a dialog
// (FR-006), a needs-update daemon says so (FR-007), and two transcripts never mix (FR-007).
test("switching to another session and back keeps the terminal: same screen, shown once, typing still works", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  const first = (await title(page).textContent()) ?? "";
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("kept-one");
  const rows = page.locator(".xterm:visible .xterm-rows");
  await expect(rows).toContainText("kept-one");
  // Mark this xterm's own element: a terminal made anew on return would not carry the mark.
  await page.locator(".xterm:visible").evaluate((el) => el.setAttribute("data-kept", "yes"));

  // A real route push to the session beside it (a transcript), then back.
  await page.getByTestId("session-row").nth(0).click();
  await expect(title(page)).not.toHaveText(first);
  await page.getByTestId("session-row").nth(1).click();
  await expect(title(page)).toHaveText(first);

  const xterm = page.locator(".xterm:visible");
  await expect(xterm).toHaveAttribute("data-kept", "yes");
  const text = (await rows.textContent()) ?? "";
  expect(text.split("kept-one").length - 1).toBe(1);
  await xterm.click();
  await page.keyboard.type("two");
  await expect(rows).toContainText("kept-onetwo");
});

test("no terminal text draws above a dialog's backdrop", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("under-the-dialog");
  await expect(page.locator(".xterm:visible .xterm-rows")).toContainText("under-the-dialog");
  await page.getByTestId("session-menu").click();
  await page.getByTestId("end-session-action").click();
  await expect(page.getByTestId("end-session-dialog")).toBeVisible();
  // Across the terminal's frame (its text, cursor and scrollbar), the topmost thing is never the terminal's.
  const above = await page.evaluate(() => {
    const r = (document.querySelector('[data-testid="terminal-frame"]') as HTMLElement).getBoundingClientRect();
    for (let i = 0; i <= 8; i += 1) {
      for (let j = 0; j <= 8; j += 1) {
        const top = document.elementsFromPoint(r.x + (r.width - 1) * (i / 8), r.y + (r.height - 1) * (j / 8))[0];
        if (top?.closest(".xterm")) return `${top.className} at ${i},${j}`;
      }
    }
    return "other";
  });
  expect(above).toBe("other");
});

test("a terminal on a needs-update daemon says so, not that the connection was lost", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  await pushChange(page, { kind: "daemon-status", daemonId: "d1", status: "needs-update" });
  const note = page.locator('[data-testid="terminal-status"]:visible');
  await expect(note).toContainText("needs an update");
  await expect(note).not.toContainText("Connection lost");
  // A daemon that is merely offline still reads as a lost connection.
  await pushChange(page, { kind: "daemon-status", daemonId: "d1", status: "offline" });
  await expect(note).toContainText("Connection lost");
});

test("two transcripts never mix when switching between sessions", async ({ page }) => {
  await signIn(page);
  const rows = page.getByTestId("session-row");
  const content = page.getByTestId("session-content");
  // Each mock transcript greets with its own session id (no role caption follows it since 2296).
  const shown = async () => ((await content.textContent()) ?? "").match(/Hello from ((?:[a-z]\d+-?)+)/)?.[1];
  await rows.nth(0).click();
  await expect.poll(shown).toBeTruthy();
  const a = (await shown())!;
  await rows.nth(2).click();
  await expect.poll(shown).not.toBe(a);
  const b = (await shown())!;
  await expect(content).not.toContainText(`Hello from ${a}`);
  await rows.nth(0).click();
  await expect.poll(shown).toBe(a);
  await expect(content).not.toContainText(`Hello from ${b}`);
});

// 2232 T023 (US4 scenario 2, FR-007): the terminal keeps `?` and Alt+N, since the page's shortcuts
// leave a focused terminal alone (`keptByTarget`).
test("? and Alt+N typed in a focused terminal reach it: no shortcut sheet, no New session", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("q? ");
  await page.keyboard.press("Alt+KeyN");
  await expect(page.locator(".xterm:visible .xterm-rows")).toContainText("q?");
  await expect(page.getByTestId("shortcut-sheet")).toHaveCount(0);
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
});

// #3128: the face is the one the app bundles, not a Fira Mono the computer may or may not have.
test("the terminal draws with the bundled monospace font, its columns measured with it", async ({ page }) => {
  await signIn(page);
  await openTerminal(page);
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("i".repeat(20) + "W".repeat(20));
  const rows = page.locator(".xterm:visible .xterm-rows");
  await expect(rows).toContainText("WWWW");
  await expect
    .poll(() =>
      rows.evaluate((el) => {
        const family = getComputedStyle(el).fontFamily.split(",")[0]!.trim().replace(/^["']|["']$/g, "");
        let loaded = false;
        document.fonts.forEach((f) => {
          if (f.family.replace(/^["']|["']$/g, "") === family && f.status === "loaded") loaded = true;
        });
        return { family, loaded };
      }),
    )
    .toEqual({ family: "FiraMono_400Regular", loaded: true });
  // A narrow and a wide letter take the same width: the grid fits the face that draws it.
  // WebKit rounds a range's box to whole pixels, so equal runs may differ by one; a face that is not
  // monospace differs by tens of pixels over 20 letters.
  await expect
    .poll(() =>
      rows.evaluate((el) => {
        const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
        const widths: number[] = [];
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
          for (const run of ["i".repeat(20), "W".repeat(20)]) {
            const at = node.textContent?.indexOf(run) ?? -1;
            if (at < 0) continue;
            const range = document.createRange();
            range.setStart(node, at);
            range.setEnd(node, at + run.length);
            widths.push(range.getBoundingClientRect().width);
          }
        }
        return widths.length === 2 ? Math.abs(widths[0]! - widths[1]!) : Infinity;
      }),
    )
    .toBeLessThanOrEqual(1);
});
