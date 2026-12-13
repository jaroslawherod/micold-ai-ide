// An AskUserQuestion call with no prompt to answer (2487), as the same question card the permission
// prompt draws, read-only: the questions and options, the status ("Awaiting your answer" while it
// runs, "No answer" once its turn ended) and the result text once there is one.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { PromptQuestion } from "./toolCards";
import { useT } from "../../i18n/IntlProvider";
import { shape, spacing } from "../../theme/tokens.generated";
import { QuestionList } from "./QuestionList";
import type { ToolStatus } from "./toolCards";

export interface AskCardProps {
  name: string;
  questions: readonly PromptQuestion[];
  status: ToolStatus;
  results: readonly string[];
}

const NONE: readonly string[][] = [];

export function AskCard({ name, questions, status, results }: AskCardProps) {
  const t = useT();
  const theme = useTheme();
  const word = t(status === "running" ? "toolCard.awaitingAnswer" : status === "noResult" ? "toolCard.noAnswer" : `toolCard.${status}`);
  return (
    <View testID="transcript-entry" role="group" accessibilityLabel={`${name}, ${word}`} style={{ gap: spacing.sm, padding: spacing.sm, borderRadius: shape.medium, borderWidth: 1, borderColor: theme.colors.outlineVariant }}>
      <Text variant="labelLarge">{name}</Text>
      <QuestionList questions={questions} chosen={NONE} disabled onToggle={() => {}} />
      <Text testID="ask-status" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
        {word}
      </Text>
      {results.map((text, i) => (
        <Text key={i} variant="bodyMedium" selectable>
          {text}
        </Text>
      ))}
    </View>
  );
}
