// A dialog that asks for one line of text (#1737): the field, the reason the text is not acceptable (the
// confirm button stays disabled meanwhile) and Cancel. `validate` returns the message id of a problem, or
// null when the text is fine; the host never sees a text that failed it.
import React, { useState } from "react";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppTextField } from "../../ui/AppTextField";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";

export interface TextEntryDialogProps {
  visible: boolean;
  title: string;
  label: string;
  initial?: string;
  validate(value: string): MessageId | null;
  confirmLabel: string;
  onConfirm(value: string): void;
  onDismiss(): void;
  testID?: string;
}

export function TextEntryDialog({ visible, title, label, initial = "", validate, confirmLabel, onConfirm, onDismiss, testID = "text-entry" }: TextEntryDialogProps) {
  const t = useT();
  const [value, setValue] = useState(initial);
  const problem = validate(value);
  // Nothing typed yet shows no complaint; the confirm button is still off.
  const shown = value === "" ? null : problem;
  const submit = () => {
    if (!problem) onConfirm(value);
  };
  return (
    <AppDialog
      visible={visible}
      size="small"
      onDismiss={onDismiss}
      title={title}
      testID={testID}
      actions={
        <>
          <AppButton testID={`${testID}-cancel`} label={t("common.cancel")} onPress={onDismiss} />
          <AppButton testID={`${testID}-confirm`} label={confirmLabel} emphasis="primary" onPress={submit} disabled={problem !== null} />
        </>
      }
    >
      <AppTextField testID={`${testID}-input`} noteTestID={`${testID}-problem`} label={label} value={value} onChangeText={setValue} onSubmitEditing={submit} autoFocus autoCapitalize="none" autoCorrect={false} error={shown ? t(shown) : undefined} />
    </AppDialog>
  );
}
