// The one wording surface for "you are a viewer" where a whole pane is replaced (#1736 R5).
import React from "react";
import { View } from "react-native";
import { Text } from "react-native-paper";
import { useT } from "../i18n/IntlProvider";
import type { MessageId } from "../i18n/catalog";
import { spacing } from "../theme/tokens.generated";

/** What the viewer cannot use here. */
export type ReadOnlyReason = "terminal" | "settings";

const MESSAGE: Record<ReadOnlyReason, MessageId> = {
  terminal: "readOnly.terminal",
  settings: "readOnly.settings",
};

export interface ReadOnlyNoticeProps {
  reason: ReadOnlyReason;
}

export function ReadOnlyNotice({ reason }: ReadOnlyNoticeProps) {
  const t = useT();
  return (
    <View testID="read-only-notice" accessible accessibilityRole="text" style={{ padding: spacing.md }}>
      <Text variant="bodyMedium">{t(MESSAGE[reason])}</Text>
    </View>
  );
}
