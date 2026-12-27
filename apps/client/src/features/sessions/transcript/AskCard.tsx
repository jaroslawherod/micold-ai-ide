// An AskUserQuestion call with no prompt to answer (2487), as the same question card the permission
// prompt draws, read-only: the questions and options, the status ("Awaiting your answer" while it
// runs, "No answer" once its turn ended) and the result text once there is one.
import React from "react";
import { View } from "react-native";
import type { PromptQuestion, ToolStatus } from "./toolCards";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppCard, AppPill, AppText } from "../../../ui";
import { QuestionList } from "./QuestionList";

export interface AskCardProps {
  name: string;
  questions: readonly PromptQuestion[];
  status: ToolStatus;
  results: readonly string[];
}

const NONE: readonly string[][] = [];

export function AskCard({ name, questions, status, results }: AskCardProps) {
  const t = useT();
  const word = t(status === "running" ? "toolCard.awaitingAnswer" : status === "noResult" ? "toolCard.noAnswer" : `toolCard.${status}`);
  return (
    <AppCard testID="transcript-entry" label={`${name}, ${word}`} gap="sm">
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="label">{name}</AppText>
        </View>
        <AppPill textTestID="ask-status" label={word} tone={status === "failed" ? "error" : status === "running" ? "warning" : "neutral"} />
      </View>
      <QuestionList questions={questions} chosen={NONE} disabled onToggle={() => {}} />
      {results.map((text, i) => (
        <AppText key={i} selectable>
          {text}
        </AppText>
      ))}
    </AppCard>
  );
}
