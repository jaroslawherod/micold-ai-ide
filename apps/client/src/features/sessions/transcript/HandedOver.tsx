// The messages handed over to a session's agent and not received yet (#3218): apart from the waiting ones, under
// a sentence that says when the agent receives them. They can no longer be changed.
import React from "react";
import { View } from "react-native";
import { useT } from "../../../i18n/IntlProvider";
import { AppListRow, AppText } from "../../../ui";
import type { HandedGroup } from "./queue";
import { oneLine } from "./toolCards";

export function HandedOver({ groups }: { groups: readonly HandedGroup[] }) {
  const t = useT();
  return groups.map(({ says, messages }) => (
    <View key={messages[0]!.id} testID="handed-group">
      <View testID="handed-says" accessibilityLiveRegion="polite">
        <AppText role="caption" tone="muted">
          {t(says)}
        </AppText>
      </View>
      {messages.map((m) => (
        <AppListRow key={m.id} testID="handed-row" title={oneLine(m.text) || t("queue.pictureOnly")} {...(m.pictures.length > 0 ? { subtitle: m.pictures.map((p) => p.name).join(", ") } : {})} />
      ))}
    </View>
  ));
}
