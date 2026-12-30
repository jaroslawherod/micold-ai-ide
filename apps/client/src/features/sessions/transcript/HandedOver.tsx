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
  // The first live region is there before it has something to say, and outlives the messages it speaks of: a
  // screen reader tells only what changes in one.
  return (groups.length > 0 ? groups : [null]).map((group, i) => (
    <View key={i} {...(group ? { testID: "handed-group" } : { style: { position: "absolute" as const } })}>
      <View {...(group ? { testID: "handed-says" } : {})} accessibilityLiveRegion="polite">
        {group ? (
          <AppText role="caption" tone="muted">
            {t(group.says)}
          </AppText>
        ) : null}
      </View>
      {group?.messages.map((m) => (
        <AppListRow key={m.id} testID="handed-row" title={oneLine(m.text) || t("queue.pictureOnly")} {...(m.pictures.length > 0 ? { subtitle: m.pictures.map((p) => p.name).join(", ") } : {})} />
      ))}
    </View>
  ));
}
