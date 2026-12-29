// "Other model…" (#1737): a typed model name, checked before anything is sent (the daemon's own rule: one
// word, not starting with `-`, at most 128 bytes). Used by the composer's Model chip and the New session dialog.
import React from "react";
import { validateModelName, type ModelNameProblem } from "@micold/protocol";
import { TextEntryDialog } from "./TextEntryDialog";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";

export const MODEL_NAME_PROBLEM: Record<ModelNameProblem, MessageId> = {
  blank: "model.invalid.blank",
  whitespace: "model.invalid.whitespace",
  flag: "model.invalid.flag",
  too_long: "model.invalid.tooLong",
};

export function ModelNameDialog({ onConfirm, onDismiss }: { onConfirm(name: string): void; onDismiss(): void }) {
  const t = useT();
  return (
    <TextEntryDialog
      visible
      testID="model-name"
      title={t("model.other.title")}
      label={t("model.other.label")}
      confirmLabel={t("model.other.confirm")}
      validate={(value) => {
        const problem = validateModelName(value);
        return problem ? MODEL_NAME_PROBLEM[problem] : null;
      }}
      onConfirm={onConfirm}
      onDismiss={onDismiss}
    />
  );
}
