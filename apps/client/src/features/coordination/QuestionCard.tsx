// A coordinator's question to the user (#2778 M4): its text, who asked, and the answer by option or by text.
// A question only the user answers takes text beside its options (BUG-2936). "Needs you" and the chat
// show the same card.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { QuestionRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { useRequest } from "../../platform/api/useRequest";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { waitsForUser } from "./child";

export function QuestionCard({
  question: q,
  focused = false,
}: {
  question: QuestionRow;
  focused?: boolean;
}) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const coordinators = useSnapshot((s) => s.snapshot?.coordinators);
  const { busy, failure, run } = useRequest();
  const [text, setText] = useState("");
  const waiting = waitsForUser(q, coordinators);
  const takesText = q.options.length === 0 || q.user_only === true;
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
          ) : null}
          {takesText ? (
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
          ) : null}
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
