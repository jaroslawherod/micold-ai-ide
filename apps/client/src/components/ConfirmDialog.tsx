// A confirmation that names what it will change (#1953 FR-005): the title, a body naming the target,
// a confirm and a cancel button. It takes translated text, because its content renders in a portal
// outside the caller's providers. While `busy` it stays open and both buttons are disabled; a refusal
// from the request shows in words in `failure`.
import React from "react";
import { Button, Dialog, Text } from "react-native-paper";
import { AppDialog } from "./AppDialog";

export interface ConfirmDialogProps {
  title: string;
  /** The sentence that names the target, e.g. "Remove Ada? ...". */
  body: string;
  confirmLabel: string;
  cancelLabel: string;
  onConfirm(): void;
  /** Cancel, Escape or a press outside; never while `busy`. */
  onDismiss(): void;
  busy?: boolean;
  /** A translated refusal of the confirmed request. */
  failure?: string | null;
  testID?: string;
}

export function ConfirmDialog({ title, body, confirmLabel, cancelLabel, onConfirm, onDismiss, busy = false, failure = null, testID = "confirm-dialog" }: ConfirmDialogProps) {
  return (
    <AppDialog visible onDismiss={onDismiss} busy={busy} testID={testID}>
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Content style={{ gap: 8 }}>
        <Text variant="bodyMedium" testID={`${testID}-body`}>
          {body}
        </Text>
        {failure ? (
          <Text accessibilityRole="alert" variant="bodySmall" testID={`${testID}-failure`}>
            {failure}
          </Text>
        ) : null}
      </Dialog.Content>
      <Dialog.Actions>
        <Button testID={`${testID}-cancel`} onPress={onDismiss} disabled={busy} accessibilityLabel={cancelLabel}>
          {cancelLabel}
        </Button>
        <Button testID={`${testID}-confirm`} onPress={onConfirm} disabled={busy} accessibilityLabel={confirmLabel}>
          {confirmLabel}
        </Button>
      </Dialog.Actions>
    </AppDialog>
  );
}
