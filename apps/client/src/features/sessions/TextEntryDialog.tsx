// A dialog that asks for one line of text (#1737): the field, the reason the text is not acceptable (the
// confirm button stays disabled meanwhile) and Cancel. `validate` returns the message id of a problem, or
// null when the text is fine; the host never sees a text that failed it.
import React, { useState } from "react";
import { Button, Dialog, Text, TextInput, useTheme } from "react-native-paper";
import { AppDialog } from "../../ui/AppDialog";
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
  const theme = useTheme();
  const [value, setValue] = useState(initial);
  const problem = validate(value);
  // Nothing typed yet shows no complaint; the confirm button is still off.
  const shown = value === "" ? null : problem;
  const submit = () => {
    if (!problem) onConfirm(value);
  };
  return (
    <AppDialog visible={visible} onDismiss={onDismiss} testID={testID}>
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Content>
        <TextInput testID={`${testID}-input`} label={label} accessibilityLabel={label} value={value} onChangeText={setValue} onSubmitEditing={submit} autoFocus autoCapitalize="none" autoCorrect={false} error={shown !== null} />
        {shown ? (
          <Text testID={`${testID}-problem`} accessibilityRole="alert" variant="bodySmall" style={{ color: theme.colors.error }}>
            {t(shown)}
          </Text>
        ) : null}
      </Dialog.Content>
      <Dialog.Actions>
        <Button testID={`${testID}-cancel`} onPress={onDismiss} accessibilityLabel={t("common.cancel")}>
          {t("common.cancel")}
        </Button>
        <Button testID={`${testID}-confirm`} onPress={submit} disabled={problem !== null} accessibilityLabel={confirmLabel}>
          {confirmLabel}
        </Button>
      </Dialog.Actions>
    </AppDialog>
  );
}
