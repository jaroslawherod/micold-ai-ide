// The messages handed over to a session's agent and not received yet (#3218): apart from the waiting ones, under
// a sentence that says when the agent receives them. They can no longer be changed; where a turn can be
// interrupted for one, a menu offers that.
import React from "react";
import { View } from "react-native";
import type { HandedView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { AppListRow, AppText } from "../../../ui";
import { OverflowMenu } from "../../../ui/OverflowMenu";
import type { HandedGroup } from "./queue";
import { interruptItem, shortName, type Focusable } from "./QueueRow";
import { oneLine } from "./toolCards";

export interface HandedOverProps {
  groups: readonly HandedGroup[];
  /** What Interrupt and send now does on a message, where it is offered. */
  interrupts(message: HandedView): (() => void) | undefined;
  /** Its menu can be opened. */
  enabled(id: number): boolean;
  register(id: number, node: Focusable | null): void;
}

export function HandedOver({ groups, interrupts, enabled, register }: HandedOverProps) {
  const t = useT();
  const row = (m: HandedView) => {
    const text = oneLine(m.text) || t("queue.pictureOnly");
    const interrupt = interrupts(m);
    return (
      <AppListRow
        key={m.id}
        testID="handed-row"
        title={text}
        {...(m.pictures.length > 0 ? { subtitle: m.pictures.map((p) => p.name).join(", ") } : {})}
        trailing={
          interrupt ? (
            <View ref={(node: unknown) => register(m.id, node as Focusable | null)}>
              <OverflowMenu testID="queue-more" label={t("queue.more", { text: shortName(text) })} disabled={!enabled(m.id)} items={[interruptItem(t("queue.interrupt"), interrupt)]} />
            </View>
          ) : undefined
        }
      />
    );
  };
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
      {group?.messages.map(row)}
    </View>
  ));
}
