// A focused control and its focus ring lie inside everything that would cut them: the window, the
// 48 px top app bar and each clipping ancestor. The ring is an outline, so it takes no room of its own.
import { expect, test, type Page } from "@playwright/test";
import { createCoordinator, openSettings, openSettingsPage, seedBoard, signIn, signInToDesk } from "./helpers";

/** The focused control: whether it has the app's ring, and, when it or the ring is cut, its name and by how many px on each side. */
function cut(page: Page): Promise<{ ringed: boolean; cut: string | null }> {
  return page.evaluate(async () => {
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    const el = document.activeElement as HTMLElement | null;
    if (!el || el === document.body) return { ringed: false, cut: null };
    // The control itself, and a ring on it or on the box around it (Paper's IconButton draws its surface there).
    let over = [0, 0, 0, 0];
    let ring = false;
    for (let ringed: HTMLElement | null = el, up = 0; ringed && up < 3; ringed = ringed.parentElement, up++) {
      const style = getComputedStyle(ringed);
      const solid = style.outlineStyle === "solid";
      ring ||= solid;
      // A scrolling region is taller or wider than the window by nature.
      if (!solid && (up > 0 || ringed.getAttribute("role") === "group")) continue;
      // Two edges to keep whole: the control's own, and the ring's, inside it when its offset says so.
      // The bar draws its 1 px bottom line (top-app-bar-line) over its controls, so a ring stays above it.
      const edges = [{ out: 0, line: 0 }, ...(solid ? [{ out: parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset), line: 1 }] : [])];
      const r = ringed.getBoundingClientRect();
      for (const { out, line } of edges) {
        let [left, top, right, bottom] = [0, 0, window.innerWidth, window.innerHeight];
        for (let p = ringed.parentElement; p; p = p.parentElement) {
          const s = getComputedStyle(p);
          const bar = p.getAttribute("data-testid") === "top-app-bar";
          const box = p.getBoundingClientRect();
          if (bar || s.overflowX !== "visible") [left, right] = [Math.max(left, box.left), Math.min(right, box.right)];
          if (bar || s.overflowY !== "visible") [top, bottom] = [Math.max(top, box.top), Math.min(bottom, box.bottom - (bar ? line : 0))];
        }
        const by = [left - (r.left - out), top - (r.top - out), r.right + out - right, r.bottom + out - bottom];
        over = over.map((v, i) => Math.max(v, by[i]! > 0.5 ? Math.round(by[i]!) : 0));
      }
    }
    if (!over.some(Boolean)) return { ringed: ring, cut: null };
    const name = el.getAttribute("data-testid") ?? el.getAttribute("aria-label") ?? el.textContent?.slice(0, 30) ?? el.tagName;
    return { ringed: ring, cut: `${name} (left ${over[0]}, top ${over[1]}, right ${over[2]}, bottom ${over[3]})` };
  });
}

/** Tabs through the page and collects the controls that are cut; fails when it met no ring at all. */
async function tabThrough(page: Page, stops = 60): Promise<string[]> {
  const found = new Set<string>();
  let rings = 0;
  for (let i = 0; i < stops; i++) {
    await page.keyboard.press("Tab");
    const at = await cut(page);
    if (at.ringed) rings++;
    if (at.cut) found.add(at.cut);
  }
  expect(rings).toBeGreaterThan(0);
  return [...found];
}

const screens: Record<string, (page: Page, wide: boolean) => Promise<unknown>> = {
  desk: (page) => signInToDesk(page),
  overview: (page) => signIn(page),
  session: async (page, wide) => {
    await signIn(page);
    if (!wide) await page.getByTestId("nav-toggle").click();
    await page.getByTestId("session-row").first().click();
    await expect(page.getByTestId("session-menu")).toBeVisible();
  },
  settings: async (page) => {
    await signIn(page);
    await openSettingsPage(page);
  },
  drawer: async (page, wide) => {
    await signIn(page);
    // Wide: the rail. Phone: the modal drawer.
    await page.getByTestId("nav-toggle").click();
    if (wide) await expect(page.getByTestId("sidebar-pane")).toHaveCount(0);
  },
  "Changes panel": async (page, wide) => {
    await signIn(page);
    if (!wide) await page.getByTestId("nav-toggle").click();
    await page.getByTestId("sidebar-tree").getByRole("button", { name: /^Show changes of feature-2/ }).first().click();
    await expect(page.getByTestId("changes-view")).toBeVisible();
  },
  "open diff": async (page, wide) => {
    await signIn(page);
    if (!wide) await page.getByTestId("nav-toggle").click();
    await page.getByTestId("sidebar-tree").getByRole("button", { name: /^Show changes of feature-2/ }).first().click();
    await page.getByTestId("changed-file").first().click();
    await expect(page.getByTestId("changes-diff")).toBeVisible();
  },
  "New session dialog": async (page, wide) => {
    await signIn(page);
    if (!wide) return false;
    await page.getByTestId("new-session-fab").click();
    await expect(page.getByTestId("new-session-dialog")).toBeVisible();
  },
  "New worktree dialog": async (page, wide) => {
    await signIn(page);
    if (!wide) await page.getByTestId("nav-toggle").click();
    await page.getByTestId("new-worktree-action").first().click();
    await expect(page.getByTestId("new-worktree-dialog")).toBeVisible();
  },
  "coordinator board": async (page, wide) => {
    // A phone keeps the board in the bar's menu.
    if (!wide) return false;
    await signInToDesk(page);
    await createCoordinator(page, "ring");
    await seedBoard(page);
    await page.getByTestId("coordinator-tab-kanban").click();
  },
  "Settings appearance": async (page) => {
    await signIn(page);
    await openSettings(page, "appearance");
  },
  "Settings projects": async (page) => {
    await signIn(page);
    await openSettings(page, "projects");
  },
};

// Geometry of one engine: the ring's size and place do not differ between browsers.
test.skip(({ browserName }) => browserName !== "chromium", "measured in Chromium");

for (const width of [390, 1280]) {
  for (const [name, open] of Object.entries(screens)) {
    test(`no focus ring is cut on the ${name} screen at ${width} px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      test.skip((await open(page, width >= 600)) === false, "not reachable at this width");
      expect(await tabThrough(page)).toEqual([]);
    });
  }
}
