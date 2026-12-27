// The kit's popover (3069, R-MENU-1's surface): free content in a panel beside its anchor, a labelled
// dialog. Escape or an outside press closes it and puts the keyboard back on the anchor; a new `subject`
// closes it, so it never shows another's content. Mounted only while open, as AppMenu is. Its children
// take plain props: the portal it renders into has no translator, API or snapshot.
import React, { useEffect, useRef, type ReactNode, type Ref } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { Menu, useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { POPOVER_WIDTH } from "../theme/layout";
import { shape, spacing } from "../theme/tokens.generated";
import { floatingShadow } from "./floating";
import { useMenuOverlay } from "./useMenuOverlay";

export interface PopoverAnchor {
  ref: Ref<React.ComponentRef<typeof View>>;
  open(): void;
  expanded: boolean;
}

export interface AppPopoverProps {
  /** The panel's accessible name. */
  label: string;
  /** What the content is about. */
  subject?: string;
  anchor(props: PopoverAnchor): ReactNode;
  children: ReactNode;
  testID?: string;
}

export function AppPopover({ label, subject, anchor, children, testID }: AppPopoverProps) {
  const theme = useTheme<AppTheme>();
  const { colors, extraColors } = theme;
  const { width, height } = useWindowDimensions();
  const { open, setOpen, anchorRef } = useMenuOverlay<React.ComponentRef<typeof View>>();
  const body = useRef<React.ComponentRef<typeof View>>(null);
  const shown = useRef(subject);
  useEffect(() => {
    if (shown.current !== subject) setOpen(false);
    shown.current = subject;
  }, [subject, setOpen]);
  // The keyboard goes into the panel, so that Tab reaches its controls.
  useEffect(() => {
    if (!open) return;
    const timer = setTimeout(() => (body.current as unknown as { focus?: () => void } | null)?.focus?.(), 0);
    return () => clearTimeout(timer);
  }, [open]);
  const node = anchor({ ref: anchorRef, open: () => setOpen(true), expanded: open });
  if (!open) return <>{node}</>;
  return (
    <Menu
      visible
      onDismiss={() => setOpen(false)}
      anchor={node as React.ReactElement}
      anchorPosition="bottom"
      contentStyle={[
        { backgroundColor: extraColors.surfaceContainerLow, borderColor: colors.outlineVariant, borderWidth: 1, borderRadius: shape.medium, paddingVertical: 0, maxWidth: width - 2 * spacing.sm },
        floatingShadow(theme, 2),
      ]}
    >
      <View ref={body} testID={testID} role="dialog" accessibilityLabel={label} tabIndex={-1} style={{ width: Math.min(POPOVER_WIDTH, width - 2 * spacing.sm) }}>
        <ScrollView style={{ maxHeight: height * 0.7 }} contentContainerStyle={{ padding: spacing.md, gap: spacing.sm }}>
          {children}
        </ScrollView>
      </View>
    </Menu>
  );
}
