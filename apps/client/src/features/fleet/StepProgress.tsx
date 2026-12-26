// An ordered list of steps, each marked done, in progress, failed or waiting by a glyph and a word,
// never colour alone (#1957 T043). The caller names the steps; the marks come from `current`, `failed`
// and `complete`: steps before the marked one are done, steps after it wait.
import React from "react";
import { View } from "react-native";
import { AppText } from "../../ui";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";

export interface ProgressStep {
  /** Identifies the step to `current` and `failed`. */
  id: string;
  /** The step's name, already translated. */
  label: string;
  /** Extra text, such as how long the step took. */
  detail?: string;
}

export interface StepProgressProps {
  steps: readonly ProgressStep[];
  /** The step in progress; the ones before it are done. */
  current?: string;
  /** The step that failed; the ones before it are done. */
  failed?: string;
  /** Every step is done (when neither `current` nor `failed` is set). */
  complete?: boolean;
}

type Mark = "done" | "current" | "failed" | "waiting";

const GLYPH: Record<Mark, string> = { done: "✓", current: "●", failed: "✕", waiting: "○" };
const LABEL: Record<Mark, MessageId> = { done: "stepProgress.done", current: "stepProgress.current", failed: "stepProgress.failed", waiting: "stepProgress.waiting" };

/** Each step's mark: the marked step's index splits done from waiting. */
export function stepMarks(steps: readonly ProgressStep[], { current, failed, complete }: Pick<StepProgressProps, "current" | "failed" | "complete">): Mark[] {
  const markedId = failed ?? current;
  const markedIndex = markedId === undefined ? -1 : steps.findIndex((s) => s.id === markedId);
  return steps.map((_, i): Mark => {
    if (markedIndex < 0) return complete ? "done" : "waiting";
    if (i < markedIndex) return "done";
    if (i === markedIndex) return failed !== undefined ? "failed" : "current";
    return "waiting";
  });
}

export function StepProgress({ steps, current, failed, complete }: StepProgressProps) {
  const t = useT();
  const marks = stepMarks(steps, { current, failed, complete });
  return (
    <View testID="step-progress" role="list" style={{ gap: spacing.xs }}>
      {steps.map((step, i) => {
        const mark = marks[i]!;
        const tone = mark === "failed" ? "danger" : mark === "waiting" ? "muted" : "default";
        const word = t(LABEL[mark]);
        return (
          <View key={step.id} accessible role="listitem" accessibilityLabel={t("stepProgress.item", { label: step.label, mark: word })} testID={`step-progress-${step.id}`} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
            <View importantForAccessibility="no" style={{ width: 16, alignItems: "center" }}>
              <AppText tone={tone}>{GLYPH[mark]}</AppText>
            </View>
            <View style={{ flexShrink: 1 }}>
              <AppText tone={tone}>{step.label}</AppText>
            </View>
            {step.detail ? (
              <AppText role="caption" tone="muted">
                {step.detail}
              </AppText>
            ) : null}
            <View style={{ marginStart: "auto" }}>
              <AppText role="labelMedium" tone={tone}>
                {word}
              </AppText>
            </View>
          </View>
        );
      })}
    </View>
  );
}
