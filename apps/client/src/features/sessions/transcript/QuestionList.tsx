// The questions of an AskUserQuestion, shared by the permission card (answerable) and the card of a
// call with no prompt (read-only, 2487): a header chip, the text and one selectable chip per option.
import React from "react";
import { View } from "react-native";
import { Chip, Text } from "react-native-paper";
import type { PromptQuestion } from "./toolCards";
import { spacing } from "../../../theme/tokens.generated";

export interface QuestionListProps {
  questions: readonly PromptQuestion[];
  /** The labels chosen per question. */
  chosen: readonly (readonly string[])[];
  disabled: boolean;
  onToggle: (question: number, label: string) => void;
}

export function QuestionList({ questions, chosen, disabled, onToggle }: QuestionListProps) {
  return (
    <>
      {questions.map((q, i) => (
        <View key={i} style={{ gap: spacing.xs }}>
          {q.header ? <Text variant="labelMedium">{q.header}</Text> : null}
          <Text>{q.text}</Text>
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
            {q.options.map((o) => (
              <Chip key={o.label} selected={chosen[i]?.includes(o.label) ?? false} disabled={disabled} onPress={() => onToggle(i, o.label)} accessibilityLabel={o.description ? `${o.label}: ${o.description}` : o.label}>
                {o.label}
              </Chip>
            ))}
          </View>
        </View>
      ))}
    </>
  );
}
