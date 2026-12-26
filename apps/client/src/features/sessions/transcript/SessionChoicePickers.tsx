// A model and an effort picker for a session that does not exist yet (#2811 FR-002, FR-006): the lists
// the session chips offer, each with "Default", and nothing typed.
import React from "react";
import { View } from "react-native";
import { modelValues } from "@micold/protocol";
import type { Translator } from "../../../i18n/translator";
import { spacing } from "../../../theme/tokens.generated";
import { ChoiceChip } from "./ChoiceChip";
import type { MessageId } from "../../../i18n/catalog";
import { choiceLabel, DEFAULT_EFFORT, DEFAULT_MODEL, EFFORT_LEVELS, effortLabel } from "./sessionChoices";

export interface ModelPickerProps {
  /** The caller's translator: a dialog renders through a portal, outside the intl provider. */
  t: Translator["t"];
  /** The chip's text, with the choice as `{model}`. */
  label: MessageId;
  /** Absent: Default. */
  model: string | null | undefined;
  /** The Settings default behind Default (#2992 FR-013). */
  named?: string | null;
  /** `null`: Default. */
  onModel(model: string | null): void;
  disabled?: boolean;
  testID: string;
}

/** One model, of those the CLI offers; a name set elsewhere stays in the list. */
export function ModelPicker({ t, label, model, named, onModel, disabled = false, testID }: ModelPickerProps) {
  const current = model ?? DEFAULT_MODEL;
  return (
    <ChoiceChip
      testID={testID}
      label={t(label, { model: choiceLabel(t, current, named) })}
      value={current}
      options={modelValues(undefined, undefined, current).map((v) => ({ value: v, label: choiceLabel(t, v, named) }))}
      onChange={(v) => onModel(v === DEFAULT_MODEL ? null : v)}
      disabled={disabled}
    />
  );
}

export interface SessionChoicePickersProps {
  /** The caller's translator: a dialog renders through a portal, outside the intl provider. */
  t: Translator["t"];
  /** Absent: Default. */
  model: string | null | undefined;
  effort: string | null | undefined;
  /** The Settings default behind the model's Default (#2992 FR-013). */
  named?: string | null;
  /** `null`: Default. */
  onModel(model: string | null): void;
  onEffort(effort: string | null): void;
  disabled?: boolean;
  testID: string;
}

export function SessionChoicePickers({ t, model, effort, named, onModel, onEffort, disabled = false, testID }: SessionChoicePickersProps) {
  const currentEffort = effort ?? DEFAULT_EFFORT;
  return (
    <View testID={testID} style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
      <ModelPicker t={t} testID={`${testID}-model`} label="model.current" model={model} named={named} onModel={onModel} disabled={disabled} />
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
