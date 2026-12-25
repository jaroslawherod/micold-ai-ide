// The coordinator's queue, to read (#2989 FR-011): the tasks still in To do, numbered in the order they are
// to be taken. They are moved and cancelled on the Board.
import React from "react";
import { View } from "react-native";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText, CutText } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { Mark } from "../Mark";
import { queueOf } from "./derive";
import { Section } from "./Section";

export function QueueList({ coordinator }: { coordinator: string }) {
  const t = useT();
  const queue = queueOf(useSnapshot((s) => s.snapshot), coordinator);
  return (
    <Section title={t("desk.queue.title")} testID="desk-queue">
      {queue.length === 0 ? (
        <AppText tone="muted" testID="desk-queue-empty">
          {t("desk.queue.empty")}
        </AppText>
      ) : null}
      {queue.map(({ task, first, hold, blocked }, at) => (
        <View key={task.id} testID={`desk-queue-${task.id}`} style={{ gap: spacing.xs }}>
          <View style={{ flexDirection: "row", gap: spacing.sm }}>
            <AppText tone="muted">{t("desk.queue.place", { place: at + 1 })}</AppText>
            <View style={{ flex: 1, minWidth: 0 }}>
              <CutText>{task.title}</CutText>
            </View>
          </View>
          {first || hold || blocked ? (
            <View style={{ flexDirection: "row", flexWrap: "wrap", columnGap: spacing.sm }}>
              {first ? <Mark icon="flag-outline" text={t("board.first.first")} /> : null}
              {hold ? <Mark icon="pause-circle-outline" text={t("desk.queue.hold")} /> : null}
              {blocked ? <Mark icon="alert-octagon-outline" text={t("desk.queue.blocked")} /> : null}
            </View>
          ) : null}
        </View>
      ))}
    </Section>
  );
}
