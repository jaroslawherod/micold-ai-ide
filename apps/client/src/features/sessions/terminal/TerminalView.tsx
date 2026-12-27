// The native build has no xterm (DOM only, plan.md constitution V): it says the terminal is web only.
// The web build resolves `TerminalView.web.tsx` instead.
import React from "react";
import { View } from "react-native";
import { Text } from "react-native-paper";
import type { DaemonId, DaemonStatus, SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";

export interface TerminalViewProps {
  daemon: DaemonId;
  sessionId: SessionId;
  /** False while another session is shown: the stream is closed and input refused (US1 scenario 7). */
  active?: boolean;
  /** The session's daemon's status. Anything but `online` closes the stream, reopened from where it was
   * when the daemon is back (M3e review); `needs-update` says so instead of "Connection lost" (#2198 FR-007). */
  daemonStatus?: DaemonStatus;
  /** False when the session was reached by Back/Forward: keyboard focus stays with the app, not the
   * terminal (#2061 T088). */
  focus?: boolean;
  /** Called when the user turns to the terminal (a pointer press on it, or a key typed into it), not
   * on a focus the browser gives back: the other of two panes opens its session (M5g2). */
  onFocusIn?: () => void;
}

// The props are the web view's; the note does not need them.
// eslint-disable-next-line @typescript-eslint/no-unused-vars
export function TerminalView(_props: TerminalViewProps) {
  const t = useT();
  return (
    <View testID="terminal-view" style={{ padding: spacing.md }}>
      <Text variant="bodyMedium">{t("terminal.webOnly")}</Text>
    </View>
  );
}
