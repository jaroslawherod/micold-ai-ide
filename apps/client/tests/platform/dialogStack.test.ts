// 2174 T001 (FR-009, research R4): one overlay stack for every dialog, drawer and menu. One Escape
// closes only the topmost overlay, never a busy one, and never one beneath it.
import { isEmpty, push, type OverlayEntry } from "../../src/platform/dialogStack";

const escape = (init: KeyboardEventInit = {}) => {
  const e = new KeyboardEvent("keydown", { key: "Escape", cancelable: true, ...init });
  window.dispatchEvent(e);
  return e;
};
const entry = (busy = false): OverlayEntry & { onDismiss: jest.Mock } => ({ onDismiss: jest.fn(), busy });

describe("dialogStack", () => {
  const removers: (() => void)[] = [];
  const open = (e: OverlayEntry) => {
    removers.push(push(e));
    return e;
  };
  afterEach(() => {
    while (removers.length) removers.pop()!();
  });

  it("dismisses only the topmost entry on one Escape and takes the key", () => {
    const below = entry();
    const top = entry();
    open(below);
    open(top);
    const e = escape();
    expect(top.onDismiss).toHaveBeenCalledTimes(1);
    expect(below.onDismiss).not.toHaveBeenCalled();
    expect(e.defaultPrevented).toBe(true);
  });

  it("leaves a busy topmost entry open, and the one beneath it too", () => {
    const below = entry();
    const top = entry(true);
    open(below);
    open(top);
    escape();
    expect(top.onDismiss).not.toHaveBeenCalled();
    expect(below.onDismiss).not.toHaveBeenCalled();
  });

  it("reads busy at key time, so an entry that stops being busy closes", () => {
    const top = open(entry(true)) as OverlayEntry & { onDismiss: jest.Mock };
    escape();
    top.busy = false;
    escape();
    expect(top.onDismiss).toHaveBeenCalledTimes(1);
  });

  it("ignores an Escape something else already took (Safari leaving fullscreen)", () => {
    const top = open(entry()) as OverlayEntry & { onDismiss: jest.Mock };
    const e = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
    e.preventDefault();
    window.dispatchEvent(e);
    expect(top.onDismiss).not.toHaveBeenCalled();
  });

  it("leaves the dialog open on an Escape that ends an IME composition (review A F5)", () => {
    const top = open(entry()) as OverlayEntry & { onDismiss: jest.Mock };
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true, isComposing: true }));
    expect(top.onDismiss).not.toHaveBeenCalled();
  });

  it("closes a menu over a dialog alone", () => {
    const dialog = entry();
    const menu = entry();
    open(dialog);
    const removeMenu = push(menu);
    menu.onDismiss.mockImplementation(removeMenu);
    escape();
    expect(menu.onDismiss).toHaveBeenCalledTimes(1);
    expect(dialog.onDismiss).not.toHaveBeenCalled();
    escape();
    expect(dialog.onDismiss).toHaveBeenCalledTimes(1);
  });

  it("reports whether any overlay is open, and forgets an entry once removed", () => {
    expect(isEmpty()).toBe(true);
    const first = entry();
    const remove = push(first);
    expect(isEmpty()).toBe(false);
    remove();
    expect(isEmpty()).toBe(true);
    escape();
    expect(first.onDismiss).not.toHaveBeenCalled();
  });

  it("ignores other keys and leaves them alone", () => {
    const top = open(entry()) as OverlayEntry & { onDismiss: jest.Mock };
    const e = escape({ key: "Enter" });
    expect(top.onDismiss).not.toHaveBeenCalled();
    expect(e.defaultPrevented).toBe(false);
  });
});

describe("dialogStack listener", () => {
  it("takes Escape before a field that stops it from bubbling (react-native-web's TextInput)", () => {
    const top = { onDismiss: jest.fn(), busy: false };
    const remove = push(top);
    const field = document.createElement("input");
    document.body.appendChild(field);
    field.addEventListener("keydown", (e) => e.stopPropagation());
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true, bubbles: true }));
    remove();
    field.remove();
    expect(top.onDismiss).toHaveBeenCalledTimes(1);
  });
});
