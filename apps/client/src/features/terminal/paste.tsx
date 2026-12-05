// A terminal session's Paste action (#2061 T035), which sits in the session header row (2174 FR-029)
// while the clipboard read and the write live in the terminal view: the view registers its paste for
// its session while mounted, and the header's button calls the one registered for the open session.
import React from "react";
import { Button } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";

const pasters = new Map<SessionId, () => void>();

/** Registers `paste` as the terminal of `id`; returns the function that unregisters it. */
export function registerPaste(id: SessionId, paste: () => void): () => void {
  pasters.set(id, paste);
  return () => {
    if (pasters.get(id) === paste) pasters.delete(id);
  };
}

/** Pastes the clipboard into the terminal of `id`, when one is shown. */
export function pasteInto(id: SessionId): void {
  pasters.get(id)?.();
}

export function TerminalPasteAction({ sessionId }: { sessionId: SessionId }) {
  const t = useT();
  return (
    <Button testID="terminal-paste" mode="text" compact onPress={() => pasteInto(sessionId)} accessibilityLabel={t("terminal.paste")}>
      {t("terminal.paste")}
    </Button>
  );
}
