// A terminal session's Paste action (#2061 T035), which sits in the session header row (2174 FR-029)
// while the clipboard read and the write live in the terminal view: the view registers its paste for
// its session while mounted, and the bar's menu item or the pane's button calls the one registered for the open session.
import React, { useCallback, useSyncExternalStore } from "react";
import { Button } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";

const pasters = new Map<SessionId, () => void>();
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((l) => l());
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** Registers `paste` as the terminal of `id`; returns the function that unregisters it. */
export function registerPaste(id: SessionId, paste: () => void): () => void {
  pasters.set(id, paste);
  changed();
  return () => {
    if (pasters.get(id) !== paste) return;
    pasters.delete(id);
    changed();
  };
}

/** Pastes the clipboard into the terminal of `id`, when one is shown. */
export function pasteInto(id: SessionId): void {
  pasters.get(id)?.();
}

/** Whether a terminal view has registered its paste for `sessionId`: the native view registers none. */
export function usePasteReady(sessionId: SessionId): boolean {
  return useSyncExternalStore(subscribe, useCallback(() => pasters.has(sessionId), [sessionId]));
}

/** A split pane's Paste button: shown only while a terminal view has registered its paste for `sessionId`: the native view
 * registers none (Review A M1b F5). */
export function TerminalPasteAction({ sessionId }: { sessionId: SessionId }) {
  const t = useT();
  if (!usePasteReady(sessionId)) return null;
  return (
    <Button testID="terminal-paste" mode="text" compact onPress={() => pasteInto(sessionId)} accessibilityLabel={t("terminal.paste")}>
      {t("terminal.paste")}
    </Button>
  );
}
