// The questions only the user answers, above the coordinator's chat (BUG-2936): an answer typed in the chat
// does not reach the runtime. Its own scroll area, so a long failure summary does not push the chat away.
import React from "react";
import { ScrollView, useWindowDimensions } from "react-native";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { needsYouQuestions } from "./child";
import { QuestionCard } from "./QuestionCard";

/** The most of the window's height the questions take before they scroll. */
const SHARE = 0.35;

export function ChatQuestions({ coordinator }: { coordinator: string }) {
  const t = useT();
  const { height } = useWindowDimensions();
  const snapshot = useSnapshot((s) => s.snapshot);
  const questions = needsYouQuestions(snapshot, coordinator).filter((q) => q.user_only);
  if (questions.length === 0) return null;
  return (
    <ScrollView
      testID="chat-questions"
      role="region"
      accessibilityLabel={t("coordinator.page.needsYou")}
      tabIndex={0}
      style={{ flexGrow: 0, flexShrink: 0, maxHeight: Math.round(height * SHARE) }}
      contentContainerStyle={{ gap: spacing.sm, paddingHorizontal: spacing.xs }}
    >
      {questions.map((q) => (
        <QuestionCard key={q.request_id} question={q} />
      ))}
    </ScrollView>
  );
}
