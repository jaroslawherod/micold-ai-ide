// The client's one dialog (2174 FR-009, contracts/client-ui.md): Paper's Dialog in a Portal that
// registers in the overlay stack while visible, so Escape closes it as its Cancel would: only when
// it is the topmost overlay and not busy with a request.
import React, { useEffect, useRef, type ReactNode } from "react";
import type { StyleProp, ViewStyle } from "react-native";
import { Dialog, Portal } from "react-native-paper";
import { push, type OverlayEntry } from "../platform/dialogStack";

export interface AppDialogProps {
  visible: boolean;
  /** Cancel: called by Escape and by a press outside the dialog, never while `busy`. */
  onDismiss(): void;
  /** A request is running: the dialog stays open, as its disabled Cancel would. */
  busy?: boolean;
  title?: string;
  children?: ReactNode;
  /** The buttons in the dialog's action row. */
  actions?: ReactNode;
  testID?: string;
  style?: StyleProp<ViewStyle>;
}

export function AppDialog({ visible, onDismiss, busy = false, title, children, actions, testID, style }: AppDialogProps) {
  // One entry per open spell, updated in place so Escape reads the current busy state and handler.
  const entry = useRef<OverlayEntry>({ onDismiss, busy });
  entry.current.onDismiss = onDismiss;
  entry.current.busy = busy;
  useEffect(() => {
    if (!visible) return;
    return push(entry.current);
  }, [visible]);
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  return (
    <Portal>
      <Dialog visible={visible} onDismiss={dismiss} dismissable={!busy} testID={testID} style={[{ width: "100%", maxWidth: 560, alignSelf: "center" }, style]}>
        {title ? <Dialog.Title>{title}</Dialog.Title> : null}
        {children}
        {actions ? <Dialog.Actions>{actions}</Dialog.Actions> : null}
      </Dialog>
    </Portal>
  );
}
