// A model and an effort picker for a session that does not exist yet (#2811 FR-002, FR-006): the lists
// the session chips offer, each with "Default", and nothing typed.
import React from "react";
import { View } from "react-native";
import { modelValues } from "@micold/protocol";
import type { Translator } from "../../../i18n/translator";
import { spacing } from "../../../theme/tokens.generated";
import { ChoiceChip } from "./ChoiceChip";
import { DEFAULT_EFFORT, DEFAULT_MODEL, EFFORT_LEVELS, effortLabel, modelLabel } from "./sessionChoices";

export interface SessionChoicePickersProps {
  /** The caller's translator: a dialog renders through a portal, outside the intl provider. */
  t: Translator["t"];
  /** Absent: Default. */
  model: string | null | undefined;
  effort: string | null | undefined;
  /** `null`: Default. */
  onModel(model: string | null): void;
  onEffort(effort: string | null): void;
  disabled?: boolean;
  testID: string;
}

export function SessionChoicePickers({ t, model, effort, onModel, onEffort, disabled = false, testID }: SessionChoicePickersProps) {
  const currentModel = model ?? DEFAULT_MODEL;
  const currentEffort = effort ?? DEFAULT_EFFORT;
  return (
    <View testID={testID} style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
      <ChoiceChip
        testID={`${testID}-model`}
        label={t("model.current", { model: modelLabel(t, currentModel) })}
        value={currentModel}
        options={modelValues(undefined, undefined, currentModel).map((v) => ({ value: v, label: modelLabel(t, v) }))}
        onChange={(v) => onModel(v === DEFAULT_MODEL ? null : v)}
        disabled={disabled}
      />
      <ChoiceChip
        testID={`${testID}-effort`}
        label={t("effort.current", { level: effortLabel(t, currentEffort) })}
        value={currentEffort}
        options={[DEFAULT_EFFORT, ...EFFORT_LEVELS].map((v) => ({ value: v, label: effortLabel(t, v) }))}
        onChange={(v) => onEffort(v === DEFAULT_EFFORT ? null : v)}
        disabled={disabled}
      />
    </View>
  );
}
