// A confirmation that names what it will change (#1953 FR-005): the title, a body naming the target,
// a confirm and a cancel button. It takes translated text, because its content renders in a portal
// outside the caller's providers; `children` get the translator again. While `busy` it stays open and both buttons are disabled; a refusal
// from the request shows in words in `failure`. Closed, it gives the focus back to what opened it.
import React, { type ReactNode } from "react";
import { ScrollView } from "react-native";
import { Button, Dialog, Text } from "react-native-paper";
import { IntlProvider } from "../i18n/IntlProvider";
import { useReturnFocus } from "../platform/returnFocus";
import { AppDialog } from "./AppDialog";

export interface ConfirmDialogProps {
  title: string;
  /** The sentence that names the target, e.g. "Remove Ada? ...". */
  body: string;
  /** What the sentence is about in full, e.g. a list; it scrolls. */
  children?: ReactNode;
  /** A sentence that says why the user is asked again. */
  notice?: string | null;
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

export function ConfirmDialog({ title, body, children, notice = null, confirmLabel, cancelLabel, onConfirm, onDismiss, busy = false, failure = null, testID = "confirm-dialog" }: ConfirmDialogProps) {
  useReturnFocus();
  return (
    <AppDialog visible onDismiss={onDismiss} busy={busy} testID={testID}>
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Content style={{ gap: 8 }}>
        <Text variant="bodyMedium" testID={`${testID}-body`}>
          {body}
        </Text>
        {children ? (
          <ScrollView tabIndex={0} style={{ maxHeight: 280 }}>
            <IntlProvider>{children}</IntlProvider>
          </ScrollView>
        ) : null}
        {notice ? (
          <Text accessibilityRole="alert" variant="bodySmall" testID={`${testID}-notice`}>
            {notice}
          </Text>
        ) : null}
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
