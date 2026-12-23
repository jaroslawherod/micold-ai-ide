// 2174 T112 (FR-031–FR-033, SC-010, data-model *Shortcut*): one registry of the client's shortcuts,
// its matchers, the gate for text fields and open overlays, and the keys each platform shows.
import { renderHook } from "@testing-library/react-native";
import { push } from "../../src/platform/dialogStack";
import {
  SHORTCUTS,
  isNewSessionKey,
  isSessionStepKey,
  isSheetKey,
  isSwitcherKey,
  shortcutKeys,
  useShortcuts,
  withShortcut,
} from "../../src/features/navigation/shortcuts";
import en from "../../src/i18n/en.json";

const k = (init: Partial<KeyboardEventInit>) => ({ key: "", code: "", altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, ...init }) as KeyboardEvent;

describe("shortcut matchers", () => {
  it("Alt+N is the physical N with Alt alone: not AltGr+N, not ń, not Ctrl/Meta/Shift", () => {
    expect(isNewSessionKey(k({ code: "KeyN", key: "n", altKey: true }))).toBe(true);
    // Option+N on macOS types a dead key; the code is still KeyN.
    expect(isNewSessionKey(k({ code: "KeyN", key: "Dead", altKey: true }))).toBe(true);
    expect(isNewSessionKey(k({ code: "KeyN", key: "ń", altKey: true, ctrlKey: true }))).toBe(false);
    expect(isNewSessionKey(k({ code: "KeyN", key: "ń" }))).toBe(false);
    expect(isNewSessionKey(k({ code: "KeyN", key: "N", altKey: true, shiftKey: true }))).toBe(false);
    expect(isNewSessionKey(k({ code: "KeyN", key: "n", altKey: true, metaKey: true }))).toBe(false);
  });

  it("? is the typed character, with or without Shift, never with Ctrl, Meta or Alt", () => {
    expect(isSheetKey(k({ key: "?", code: "Slash", shiftKey: true }))).toBe(true);
    expect(isSheetKey(k({ key: "?", code: "Minus" }))).toBe(true);
    expect(isSheetKey(k({ key: "/", code: "Slash" }))).toBe(false);
    expect(isSheetKey(k({ key: "?", ctrlKey: true }))).toBe(false);
    expect(isSheetKey(k({ key: "?", altKey: true }))).toBe(false);
  });

  it("the moved Ctrl/Cmd+K and Alt+arrow matchers behave as before", () => {
    expect(isSwitcherKey(k({ key: "k", ctrlKey: true }))).toBe(true);
    expect(isSwitcherKey(k({ key: "K", metaKey: true }))).toBe(true);
    expect(isSwitcherKey(k({ key: "k" }))).toBe(false);
    expect(isSwitcherKey(k({ key: "k", ctrlKey: true, shiftKey: true }))).toBe(false);
    expect(isSessionStepKey(k({ key: "ArrowDown", altKey: true }))).toBe(true);
    expect(isSessionStepKey(k({ key: "ArrowUp", altKey: true }))).toBe(true);
    expect(isSessionStepKey(k({ key: "ArrowDown", altKey: true, ctrlKey: true }))).toBe(false);
    expect(isSessionStepKey(k({ key: "x", altKey: true }))).toBe(false);
  });

  it("writes keys with Cmd and Option on macOS", () => {
    expect(shortcutKeys("newSession", true)).toBe("Option+N");
    expect(shortcutKeys("newSession", false)).toBe("Alt+N");
    expect(shortcutKeys("switcher", true)).toBe("Cmd+K");
    expect(shortcutKeys("switcher", false)).toBe("Ctrl+K");
  });

  it("every shortcut has a catalog label, so the sheet lists every one (SC-010)", () => {
    const ids = SHORTCUTS.map((s) => s.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const s of SHORTCUTS) expect(Object.keys(en)).toContain(s.label);
    for (const id of ["switcher", "next", "previous", "newSession", "sheet", "send", "newline", "olderMessage", "newerMessage", "close"]) expect(ids).toContain(id);
  });

  it("names Up and Down of the composer's history, which the composer handles itself (2376 FR-013)", () => {
    for (const [id, keys] of [["olderMessage", "Up"], ["newerMessage", "Down"]] as const) {
      expect(SHORTCUTS.find((s) => s.id === id)).toEqual({ id, label: `shortcuts.${id}`, keys: { mac: keys, other: keys }, scope: "composer", guarded: false });
    }
  });

  it("a tooltip names the shortcut after the label", () => {
    expect(withShortcut("New session", "newSession")).toMatch(/^New session \((Alt|Option)\+N\)$/);
    expect(withShortcut("Settings", undefined)).toBe("Settings");
  });
});

describe("useShortcuts", () => {
  const press = (init: KeyboardEventInit, target: EventTarget = document) => {
    const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(e);
    return e;
  };

  it("runs the matched handler and takes the key; a key with no handler is left alone", async () => {
    const handlers = { switcher: jest.fn(), newSession: jest.fn(), sheet: jest.fn(), next: jest.fn(), previous: jest.fn() };
    const { unmount } = await renderHook(() => useShortcuts(handlers));
    expect(press({ key: "k", ctrlKey: true }).defaultPrevented).toBe(true);
    press({ key: "n", code: "KeyN", altKey: true });
    press({ key: "?", shiftKey: true });
    press({ key: "ArrowDown", altKey: true });
    press({ key: "ArrowUp", altKey: true });
    expect(press({ key: "x" }).defaultPrevented).toBe(false);
    for (const f of Object.values(handlers)) expect(f).toHaveBeenCalledTimes(1);
    await unmount();
    press({ key: "k", ctrlKey: true });
    expect(handlers.switcher).toHaveBeenCalledTimes(1);
  });

  it("skips Alt+N, ? and the steps in a text field and while an overlay is open; Ctrl+K still opens", async () => {
    const handlers = { switcher: jest.fn(), newSession: jest.fn(), sheet: jest.fn(), next: jest.fn() };
    const { unmount } = await renderHook(() => useShortcuts(handlers));
    const field = document.createElement("input");
    document.body.appendChild(field);
    press({ key: "n", code: "KeyN", altKey: true }, field);
    press({ key: "?" }, field);
    press({ key: "ArrowDown", altKey: true }, field);
    const off = push({ onDismiss: () => undefined });
    press({ key: "n", code: "KeyN", altKey: true });
    press({ key: "?" });
    press({ key: "k", ctrlKey: true });
    off();
    expect(handlers.newSession).not.toHaveBeenCalled();
    expect(handlers.sheet).not.toHaveBeenCalled();
    expect(handlers.next).not.toHaveBeenCalled();
    expect(handlers.switcher).toHaveBeenCalledTimes(1);
    press({ key: "?" });
    expect(handlers.sheet).toHaveBeenCalledTimes(1);
    field.remove();
    await unmount();
  });

  it("leaves a key already taken alone", async () => {
    const handlers = { switcher: jest.fn() };
    const { unmount } = await renderHook(() => useShortcuts(handlers));
    const taken = new KeyboardEvent("keydown", { key: "k", ctrlKey: true, cancelable: true });
    taken.preventDefault();
    document.dispatchEvent(taken);
    expect(handlers.switcher).not.toHaveBeenCalled();
    await unmount();
  });
});
