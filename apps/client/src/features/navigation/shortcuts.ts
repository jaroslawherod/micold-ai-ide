// The client's keyboard shortcuts (2174 FR-031–FR-033, research R10, data-model *Shortcut*): one
// registry that the page's one keydown handler and the "?" sheet both read, so the sheet lists every
// shortcut there is (SC-010). The terminal leaves the session-step keys to the page.
import { useEffect, useRef } from "react";
import { Platform } from "react-native";
import type { MessageId } from "../../i18n/catalog";
import { isEmpty } from "../../platform/dialogStack";
import { isMac } from "../../platform/keyboard";

export type ShortcutId = "switcher" | "next" | "previous" | "newSession" | "sheet" | "send" | "newline" | "olderMessage" | "newerMessage" | "close";

/** The part of a keyboard event a matcher reads. */
export type KeyLike = Pick<KeyboardEvent, "key" | "code" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey">;

export interface Shortcut {
  id: ShortcutId;
  /** What it does, as the sheet names it. */
  label: MessageId;
  /** How the sheet and tooltips write its keys. */
  keys: { mac: string; other: string };
  /** The page's handler takes the key when this matches; absent for keys a widget handles itself. */
  match?(e: KeyLike): boolean;
  /** Where it works: anywhere on the page, in the composer, or in an open dialog. */
  scope: "global" | "composer" | "dialog";
  /** Left to a text field or an open overlay, which keep the key (Alt+N, "?", Alt+arrows). */
  guarded: boolean;
}

const only = (e: KeyLike, mods: { alt?: boolean; mod?: boolean; shift?: boolean }) =>
  e.altKey === !!mods.alt && (e.ctrlKey || e.metaKey) === !!mods.mod && (e.ctrlKey && e.metaKey) === false && (mods.shift === undefined || e.shiftKey === mods.shift);

/** Ctrl+K / Cmd+K: the quick switcher. */
export const isSwitcherKey = (e: KeyLike) => only(e, { mod: true, shift: false }) && e.key.toLowerCase() === "k";

/** Alt+ArrowDown / Alt+ArrowUp with no other modifier (#2061 T089). */
export function isSessionStepKey(e: KeyLike): boolean {
  return only(e, { alt: true, shift: false }) && (e.key === "ArrowDown" || e.key === "ArrowUp");
}

/** Alt+N (Option+N): the physical N key, since Option+N is a dead key on macOS; AltGr (Ctrl+Alt) is not it. */
export const isNewSessionKey = (e: KeyLike) => e.code === "KeyN" && only(e, { alt: true, shift: false });

/** "?" as typed, on whatever layout (Shift is how most type it). */
export const isSheetKey = (e: KeyLike) => e.key === "?" && only(e, {});

export const SHORTCUTS: readonly Shortcut[] = [
  { id: "sheet", label: "shortcuts.sheet", keys: { mac: "?", other: "?" }, match: isSheetKey, scope: "global", guarded: true },
  { id: "switcher", label: "shortcuts.switcher", keys: { mac: "Cmd+K", other: "Ctrl+K" }, match: isSwitcherKey, scope: "global", guarded: false },
  { id: "newSession", label: "shortcuts.newSession", keys: { mac: "Option+N", other: "Alt+N" }, match: isNewSessionKey, scope: "global", guarded: true },
  { id: "next", label: "shortcuts.next", keys: { mac: "Option+Down", other: "Alt+Down" }, match: (e) => isSessionStepKey(e) && e.key === "ArrowDown", scope: "global", guarded: true },
  { id: "previous", label: "shortcuts.previous", keys: { mac: "Option+Up", other: "Alt+Up" }, match: (e) => isSessionStepKey(e) && e.key === "ArrowUp", scope: "global", guarded: true },
  { id: "send", label: "shortcuts.send", keys: { mac: "Enter", other: "Enter" }, scope: "composer", guarded: false },
  { id: "newline", label: "shortcuts.newline", keys: { mac: "Option+Enter, Shift+Enter", other: "Alt+Enter, Shift+Enter" }, scope: "composer", guarded: false },
  { id: "olderMessage", label: "shortcuts.olderMessage", keys: { mac: "Up", other: "Up" }, scope: "composer", guarded: false },
  { id: "newerMessage", label: "shortcuts.newerMessage", keys: { mac: "Down", other: "Down" }, scope: "composer", guarded: false },
  { id: "close", label: "shortcuts.close", keys: { mac: "Escape", other: "Escape" }, scope: "dialog", guarded: false },
];

/** A shortcut's keys as this platform writes them: Cmd and Option on macOS. */
export function shortcutKeys(id: ShortcutId, mac = isMac()): string {
  const s = SHORTCUTS.find((x) => x.id === id)!;
  return mac ? s.keys.mac : s.keys.other;
}

/** A tooltip naming its control's shortcut (FR-032). */
export const withShortcut = (label: string, id: ShortcutId | undefined) => (id ? `${label} (${shortcutKeys(id)})` : label);

/** Whether a guarded key stays with its target: an open overlay, or a text field. The terminal's own
 * field keeps every key but the session steps, which it leaves to the page. */
export function keptByTarget(e: KeyboardEvent, id: ShortcutId): boolean {
  if (!isEmpty() || (typeof document !== "undefined" && document.querySelector('[aria-modal="true"]'))) return true;
  const el = e.target instanceof Element ? e.target : null;
  if (!el) return false;
  if (el.closest(".xterm")) return id !== "next" && id !== "previous";
  return el.matches("input, textarea, select, [contenteditable='true'], [contenteditable='']");
}

/** The shortcut the page takes for `e`, if any: guarded ones only outside text fields and overlays. */
export function shortcutFor(e: KeyboardEvent): Shortcut | undefined {
  return SHORTCUTS.find((s) => s.match?.(e) && !(s.guarded && keptByTarget(e, s.id)));
}

export type ShortcutHandlers = Partial<Record<ShortcutId, () => void>>;

/** The page's one keydown handler, on web, while mounted: runs the matched shortcut's handler. A key
 * with no handler here, or already taken by something focused, is left alone. */
export function useShortcuts(handlers: ShortcutHandlers): void {
  const current = useRef(handlers);
  current.current = handlers;
  useEffect(() => {
    if (Platform.OS !== "web" || typeof document === "undefined") return;
    const listener = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const s = shortcutFor(e);
      const run = s && current.current[s.id];
      if (!run) return;
      e.preventDefault();
      run();
    };
    document.addEventListener("keydown", listener);
    return () => document.removeEventListener("keydown", listener);
  }, []);
}
