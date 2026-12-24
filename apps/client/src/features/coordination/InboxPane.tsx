// A coordinator's "Needs you" inbox (#2778 M4, US4, FR-032, FR-033, FR-036): each question with its
// request id, asker, text and options; the user answers by text or option, is told when someone
// answered first, and dismisses a question whose asker is gone. The feed carries every change.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { QuestionRow, TaskRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { RelativeTime } from "../../ui/RelativeTime";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { overdueItems } from "./board";
import { inboxQuestions, waitsForUser } from "./child";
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

function QuestionCard({
  question: q,
  focused,
}: {
  question: QuestionRow;
  focused: boolean;
}) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const coordinators = useSnapshot((s) => s.snapshot?.coordinators);
  const { busy, failure, run } = useRequest();
  const [text, setText] = useState("");
  const waiting = waitsForUser(q, coordinators);
  const answer = (value: { text: string } | { option: string }) =>
    run(
      () => orchestrator.answerQuestion(q.request_id, value),
      () => setText(""),
    );
  return (
    <View
      testID={`question-${q.request_id}`}
      accessibilityLabel={q.subject}
      style={{
        gap: spacing.xs,
        paddingVertical: spacing.xs,
        borderStartWidth: focused ? 3 : 0,
        paddingStart: focused ? spacing.sm : 0,
      }}
    >
      <Text variant="bodyLarge">{q.subject}</Text>
      {q.body ? <Text variant="bodyMedium">{q.body}</Text> : null}
      <Text variant="bodySmall" testID={`question-from-${q.request_id}`}>
        {t("question.from", {
          asker: q.asker_unit ?? q.asker_session,
          request: q.request_id,
        })}
      </Text>
      {q.status === "answered" ? (
        <Text variant="bodySmall" testID={`question-answered-${q.request_id}`}>
          {q.answered_by?.kind === "user"
            ? t("question.answeredBy.user", {
                name: q.answered_by.name ?? "",
                answer: q.answer ?? "",
              })
            : t("question.answeredBy.coordinator", { answer: q.answer ?? "" })}
        </Text>
      ) : null}
      {q.status === "asker_gone" ? (
        <View style={{ gap: spacing.xs }}>
          <Text
            variant="bodySmall"
            testID={`question-asker-gone-${q.request_id}`}
          >
            {t("question.askerGone")}
          </Text>
          {mayChange ? (
            <Button
              mode="outlined"
              compact
              disabled={busy}
              testID={`question-dismiss-${q.request_id}`}
              onPress={() =>
                run(
                  () => orchestrator.dismissQuestion(q.request_id),
                  () => {},
                )
              }
              style={{ alignSelf: "flex-start" }}
            >
              {t("question.dismiss")}
            </Button>
          ) : null}
        </View>
      ) : null}
      {waiting && mayChange ? (
        <View style={{ gap: spacing.xs }}>
          {q.options.length > 0 ? (
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                gap: spacing.xs,
              }}
            >
              {q.options.map((option) => (
                <Button
                  key={option}
                  mode="outlined"
                  compact
                  disabled={busy}
                  accessibilityLabel={t("question.option", { option })}
                  onPress={() => answer({ option })}
                >
                  {option}
                </Button>
              ))}
            </View>
          ) : (
            <>
              <TextInput
                dense
                mode="outlined"
                label={t("question.answerLabel")}
                accessibilityLabel={t("question.answerLabel")}
                accessibilityHint={q.subject}
                value={text}
                onChangeText={setText}
                testID={`question-text-${q.request_id}`}
              />
              <Button
                mode="contained"
                compact
                disabled={busy || text.trim() === ""}
                testID={`question-send-${q.request_id}`}
                onPress={() => answer({ text })}
                style={{ alignSelf: "flex-start" }}
              >
                {t("question.send")}
              </Button>
            </>
          )}
        </View>
      ) : null}
      {failure ? (
        <Text
          accessibilityRole="alert"
          variant="bodySmall"
          testID={`question-failure-${q.request_id}`}
        >
          {t(failure)}
        </Text>
      ) : null}
    </View>
  );
}
