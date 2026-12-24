// A coordinator's "Needs you" inbox (#2778 M4, US4, FR-032, FR-033, FR-036): each question with its
// request id, asker, text and options; the user answers by text or option, is told when someone
// answered first, and dismisses a question whose asker is gone. The feed carries every change.
import React from "react";
import { View } from "react-native";
import { Text } from "react-native-paper";
import type { TaskRow } from "@micold/protocol";
import { RelativeTime } from "../../ui/RelativeTime";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { overdueItems } from "./board";
import { inboxQuestions } from "./child";
import { QuestionCard } from "./QuestionCard";
import { useItemText } from "./useItemText";

export function InboxPane({
  coordinator,
  focus,
}: {
  coordinator: string;
  focus?: string;
}) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const questions = inboxQuestions(snapshot, coordinator);
  const overdue = overdueItems(snapshot, coordinator);
  return (
    <View
      testID="coordinator-needs-you"
      role="region"
      accessibilityLabel={t("coordinator.page.needsYou")}
      style={{ gap: spacing.sm }}
    >
      <Text variant="titleMedium" role="heading" aria-level={2}>
        {t("coordinator.page.needsYou")}
      </Text>
      {questions.length === 0 && overdue.length === 0 ? (
        <Text variant="bodySmall" testID="needs-you-empty">
          {t("coordinator.page.needsYouEmpty")}
        </Text>
      ) : null}
      {overdue.map((task) => (
        <OverdueCard key={task.id} task={task} />
      ))}
      {questions.map((q) => (
        <QuestionCard
          key={q.request_id}
          question={q}
          focused={q.request_id === focus}
        />
      ))}
    </View>
  );
}

/** An item that waits in REVIEW/SHIP longer than its project allows (#2814 FR-046). It is decided on the board. */
function OverdueCard({ task }: { task: TaskRow }) {
  const t = useT();
  const { wait, error } = useItemText()(task);
  return (
    <View testID={`needs-you-review-${task.id}`} role="group" accessibilityLabel={task.title} style={{ gap: spacing.xs, paddingVertical: spacing.xs }}>
      <Text variant="bodyLarge">{task.title}</Text>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
        <Text variant="bodySmall">{t("needsYou.review.since")}</Text>
        <RelativeTime at={task.phase_since * 1000} />
      </View>
      {wait ? <Text variant="bodyMedium">{wait}</Text> : null}
      {error ? <Text variant="bodySmall">{error}</Text> : null}
      <Text variant="bodySmall">{t("needsYou.review.hint")}</Text>
    </View>
  );
}
