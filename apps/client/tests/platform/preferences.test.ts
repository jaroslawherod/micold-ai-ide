// Browser preferences (2174 T047, data-model *Browser preferences*): theme and drawer, each validated
// on read, kept in memory for the page's life when the storage throws.
import {
  DRAWER_COLLAPSED_KEY,
  DRAWER_WIDTH_KEY,
  SIDE_WIDTH_KEY,
  THEME_KEY,
  createPreferencesStore,
} from "../../src/platform/preferences";
import type { KeyValueStorage } from "../../src/platform/storage";

function fakeStorage(initial: Record<string, string> = {}) {
  const data: Record<string, string> = { ...initial };
  const storage: KeyValueStorage = { getItem: (k) => data[k] ?? null, setItem: (k, v) => void (data[k] = v) };
  return { data, storage };
}

const load = (initial: Record<string, string>) => createPreferencesStore({ storage: fakeStorage(initial).storage }).getState();

describe("browser preferences", () => {
  it("uses the documented keys", () => {
    expect([THEME_KEY, DRAWER_WIDTH_KEY, DRAWER_COLLAPSED_KEY]).toEqual(["micold.theme", "micold.drawer.width", "micold.drawer.collapsed"]);
  });

  it("defaults to system theme, a 300 px open drawer", () => {
    expect(load({})).toMatchObject({ theme: "system", drawerWidth: 300, drawerCollapsed: false });
  });

  it.each(["system", "light", "dark"])("reads the theme %s", (theme) => {
    expect(load({ [THEME_KEY]: theme }).theme).toBe(theme);
  });

  it.each(["", "Dark", "blue"])("reads an unknown theme %p as system", (theme) => {
    expect(load({ [THEME_KEY]: theme }).theme).toBe("system");
  });

  it.each([
    ["360", 360],
    ["100", 240],
    ["9999", 480],
    ["300.7", 301],
    ["wide", 300],
    ["", 300],
  ])("reads the drawer width %p as %p", (stored, width) => {
    expect(load({ [DRAWER_WIDTH_KEY]: stored }).drawerWidth).toBe(width);
  });

  it.each([
    ["true", true],
    ["false", false],
    ["yes", false],
    ["1", false],
  ])("reads collapsed %p as %p", (stored, collapsed) => {
    expect(load({ [DRAWER_COLLAPSED_KEY]: stored }).drawerCollapsed).toBe(collapsed);
  });

  it("writes each change under its key, clamping the width", () => {
    const { data, storage } = fakeStorage();
    const store = createPreferencesStore({ storage });
    store.getState().setTheme("dark");
    store.getState().setDrawerWidth(1000);
    store.getState().setDrawerCollapsed(true);
    expect(store.getState()).toMatchObject({ theme: "dark", drawerWidth: 480, drawerCollapsed: true });
    expect(data).toEqual({ [THEME_KEY]: "dark", [DRAWER_WIDTH_KEY]: "480", [DRAWER_COLLAPSED_KEY]: "true" });
  });

  it("keeps the values in memory without an error when the storage throws", () => {
    const throwing: KeyValueStorage = {
      getItem: () => {
        throw new Error("SecurityError");
      },
      setItem: () => {
        throw new Error("QuotaExceededError");
      },
    };
    const store = createPreferencesStore({ storage: throwing });
    expect(store.getState().theme).toBe("system");
    expect(() => store.getState().setTheme("light")).not.toThrow();
    expect(() => store.getState().setDrawerCollapsed(true)).not.toThrow();
    expect(store.getState()).toMatchObject({ theme: "light", drawerCollapsed: true });
  });
});

// 3069 FR-202: the desk's right column, hidden or shown, and on the board only when asked.
describe("the side column's choices", () => {
  it("default to shown beside the chat and hidden on the board", () => {
    expect(load({})).toMatchObject({ sideHidden: false, wideSideShown: false });
  });

  it("are written and read again", () => {
    const { data, storage } = fakeStorage();
    const store = createPreferencesStore({ storage });
    store.getState().setSideHidden(true);
    store.getState().setWideSideShown(true);
    expect(data).toMatchObject({ "micold.desk.sideHidden": "true", "micold.desk.wideSideShown": "true" });
    expect(createPreferencesStore({ storage }).getState()).toMatchObject({ sideHidden: true, wideSideShown: true });
  });
});

describe("the side column's width", () => {
  it.each([
    [undefined, 340],
    ["500", 500],
    ["100", 280],
    ["9999", 720],
    ["400.6", 401],
    ["wide", 340],
    ["", 340],
  ])("reads %p as %p", (stored, width) => {
    expect(load(stored === undefined ? {} : { [SIDE_WIDTH_KEY]: stored }).sideWidth).toBe(width);
  });

  it("is clamped, written and read again", () => {
    const { data, storage } = fakeStorage();
    createPreferencesStore({ storage }).getState().setSideWidth(1000);
    expect(data).toEqual({ "micold.desk.sideWidth": "720" });
    expect(createPreferencesStore({ storage }).getState().sideWidth).toBe(720);
  });
});
