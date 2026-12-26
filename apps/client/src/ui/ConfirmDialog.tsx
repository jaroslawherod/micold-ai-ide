// A confirmation that names what it will change (#1953 FR-005): the title, a body naming the target,
// a confirm and a cancel button. It takes translated text, because its content renders in a portal
// outside the caller's providers; `children` get the translator again. While `busy` it stays open and both buttons are disabled; a refusal
// from the request shows in words in `failure`. Closed, it gives the focus back to what opened it.
import React, { type ReactNode } from "react";
import { IntlProvider } from "../i18n/IntlProvider";
import { useReturnFocus } from "../platform/returnFocus";
import { AppButton } from "./AppButton";
import { AppDialog, AppDialogScroll } from "./AppDialog";
import { AppText } from "./AppText";

export interface ConfirmDialogProps {
  title: string;
  /** The sentence that names the target, e.g. "Remove Ada? ...". */
  body: string;
  /** What the sentence is about in full, e.g. a list; it scrolls. */
  children?: ReactNode;
  /** A sentence that says why the user is asked again. */
  notice?: string | null;
  confirmLabel: string;
  /** What it confirms removes or stops something for good. */
  destructive?: boolean;
  cancelLabel: string;
  onConfirm(): void;
  /** Cancel, Escape or a press outside; never while `busy`. */
  onDismiss(): void;
  busy?: boolean;
  /** A translated refusal of the confirmed request. */
  failure?: string | null;
  testID?: string;
}

export function ConfirmDialog({ title, body, children, notice = null, confirmLabel, destructive = false, cancelLabel, onConfirm, onDismiss, busy = false, failure = null, testID = "confirm-dialog" }: ConfirmDialogProps) {
  useReturnFocus();
  return (
    <AppDialog
      visible
      size="small"
      onDismiss={onDismiss}
      busy={busy}
      title={title}
      testID={testID}
      actions={
        <>
          <AppButton testID={`${testID}-cancel`} label={cancelLabel} onPress={onDismiss} disabled={busy} />
          <AppButton testID={`${testID}-confirm`} label={confirmLabel} emphasis={destructive ? "destructive" : "primary"} onPress={onConfirm} disabled={busy} />
        </>
      }
    >
      <AppText testID={`${testID}-body`}>{body}</AppText>
      {children ? (
        <AppDialogScroll tabStop maxHeight={280}>
          <IntlProvider>{children}</IntlProvider>
        </AppDialogScroll>
      ) : null}
      {notice ? (
        <AppText role="caption" accessibilityRole="alert" testID={`${testID}-notice`}>
          {notice}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID={`${testID}-failure`}>
          {failure}
        </AppText>
      ) : null}
    </AppDialog>
  );
}
