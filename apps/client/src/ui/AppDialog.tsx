// The client's one dialog (2174 FR-009, contracts/client-ui.md; R-DIALOG-1): Paper's Dialog in a Portal that
// registers in the overlay stack while visible, so Escape closes it as its Cancel would: only when
// it is the topmost overlay and not busy with a request. The surface, the title and the action row are the kit's.
import React, { useEffect, useRef, type ReactNode } from "react";
import { ScrollView, View, type StyleProp, type ViewStyle } from "react-native";
import { Dialog, Portal, useTheme } from "react-native-paper";
import { push, type OverlayEntry } from "../platform/dialogStack";
import type { AppTheme } from "../theme/buildTheme";
import { shape, spacing } from "../theme/tokens.generated";
import { AppText } from "./AppText";
import { floatingShadow } from "./floating";

/** The widest a dialog gets: 400 px as the approved mockup, 560 px for a large form, 900 px (`wide`) for long
 * text, such as the composer's large editor. */
const MAX_WIDTH = { small: 400, large: 560, wide: 900 } as const;

export interface AppDialogProps {
  visible: boolean;
  /** Cancel: called by Escape and by a press outside the dialog, never while `busy`. */
  onDismiss(): void;
  /** A request is running: the dialog stays open, as its disabled Cancel would. */
  busy?: boolean;
  size?: keyof typeof MAX_WIDTH;
  title?: string;
  children?: ReactNode;
  /** The buttons in the dialog's action row, the primary one last. */
  actions?: ReactNode;
  testID?: string;
  style?: StyleProp<ViewStyle>;
}

export function AppDialog({ visible, onDismiss, busy = false, size = "small", title, children, actions, testID, style }: AppDialogProps) {
  // One entry per open spell, updated in place so Escape reads the current busy state and handler.
  const entry = useRef<OverlayEntry>({ onDismiss, busy });
  entry.current.onDismiss = onDismiss;
  entry.current.busy = busy;
  useEffect(() => {
    if (!visible) return;
    return push(entry.current);
  }, [visible]);
  const theme = useTheme<AppTheme>();
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  return (
    <Portal>
      <Dialog
        visible={visible}
        onDismiss={dismiss}
        dismissable={!busy}
        testID={testID}
        style={[
          {
            width: "100%",
            maxWidth: MAX_WIDTH[size],
            alignSelf: "center",
            backgroundColor: theme.extraColors.surfaceContainerLow,
            borderColor: theme.colors.outlineVariant,
            borderWidth: 1,
            borderRadius: shape.large,
          },
          floatingShadow(theme, 3),
          style,
        ]}
      >
        {/* One child: Paper adds its own margin to the first. Without an action row the content pads its own end. */}
        <View style={{ flexShrink: 1, gap: spacing.md, marginTop: 0, padding: spacing.lg, paddingBottom: actions ? spacing.lg : 0 }}>
          {title ? <AppText role="title">{title}</AppText> : null}
          {children}
          {actions ? <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>{actions}</View> : null}
        </View>
      </Dialog>
    </Portal>
  );
}

export interface AppDialogScrollProps {
  children: ReactNode;
  /** The tallest it gets; without it, what the dialog has room for. */
  maxHeight?: number;
  /** A tab stop, so that the keyboard can scroll what holds nothing to focus. */
  tabStop?: boolean;
  testID?: string;
}

/** The part of a dialog that scrolls when it is taller than its room; the title and the buttons stay. */
export function AppDialogScroll({ children, maxHeight, tabStop = false, testID }: AppDialogScrollProps) {
  return (
    <ScrollView testID={testID} tabIndex={tabStop ? 0 : undefined} style={{ flexGrow: 0, flexShrink: 1, maxHeight }} contentContainerStyle={{ gap: spacing.sm }}>
      {children}
    </ScrollView>
  );
}
