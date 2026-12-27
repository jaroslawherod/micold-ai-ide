// The questions of an AskUserQuestion, shared by the permission card (answerable) and the card of a
// call with no prompt (read-only, 2487): a header, the text and one selectable option per answer.
import React from "react";
import { View } from "react-native";
import type { PromptQuestion } from "./toolCards";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppText } from "../../../ui";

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
          {q.header ? (
            <AppText role="labelMedium" tone="muted">
              {q.header}
            </AppText>
          ) : null}
          <AppText>{q.text}</AppText>
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm, paddingTop: spacing.xs }}>
            {q.options.map((o) => {
              const selected = chosen[i]?.includes(o.label) ?? false;
              return (
                <View key={o.label} style={{ maxWidth: "100%" }}>
                  <AppButton
                    emphasis="tonal"
                    label={o.label}
                    {...(selected ? { icon: "check" } : {})}
                    selected={selected}
                    disabled={disabled}
                    onPress={() => onToggle(i, o.label)}
                    accessibilityLabel={o.description ? `${o.label}: ${o.description}` : o.label}
                  />
                </View>
              );
            })}
          </View>
        </View>
      ))}
    </>
  );
}
