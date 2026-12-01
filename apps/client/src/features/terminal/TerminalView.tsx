// The native build has no xterm (DOM only, plan.md constitution V): it says the terminal is web only.
// The web build resolves `TerminalView.web.tsx` instead.
import React from "react";
import { View } from "react-native";
import { Text } from "react-native-paper";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";

export interface TerminalViewProps {
  daemon: DaemonId;
  sessionId: SessionId;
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
