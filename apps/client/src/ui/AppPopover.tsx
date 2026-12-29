// The kit's popover (3069, R-MENU-1's surface): free content in a panel beside its anchor, a labelled
// dialog. Escape or an outside press closes it and puts the keyboard back on the anchor; a new `subject`
// closes it, so it never shows another's content. Mounted only while open, as AppMenu is. Its children
// take plain props: the portal it renders into has no translator, API or snapshot. Paper measures it once,
// so it is kept in the window here: from the lower half it stands on its anchor and grows upwards, from
// the upper half it scrolls in the room under its anchor. A resize of the window closes it.
import React, { useCallback, useEffect, useRef, useState, type ReactNode, type Ref } from "react";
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
  // Stable: Paper takes its resize listener away when this changes, and adds none again.
  const close = useCallback(() => setOpen(false), [setOpen]);
  /** Where the anchor's top, foot, left and right edge are. */
  const [at, setAt] = useState({ top: 0, foot: 0, start: 0, end: 0 });
  // Once open: Paper wraps the anchor, so the node from before the press is gone.
  useEffect(() => {
    if (open) anchorRef.current?.measureInWindow?.((x, y, w, h) => setAt({ top: y, foot: y + h, start: x, end: x + w }));
  }, [open, height, anchorRef]);
  const low = at.foot > height / 2;
  const room = Math.min(height * 0.7, (low ? at.top : height - at.foot) - 2 * spacing.sm);
  // Paper starts the panel at its anchor's left edge, or ends it at the right one where it does not fit: it is
  // no wider than the larger room of the two (right to left, the anchor is near the left edge).
  const wide = Math.min(POPOVER_WIDTH, width - 2 * spacing.sm);
  const panel = at.end > 0 && at.end + wide > width ? Math.min(wide, Math.max(at.end, width - at.start) - spacing.sm) : wide;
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
      onDismiss={close}
      anchor={node as React.ReactElement}
      anchorPosition="bottom"
      {...(low ? { style: { top: "auto" as const, bottom: height - at.top + spacing.sm } } : {})}
      contentStyle={[
        { backgroundColor: extraColors.surfaceContainerLow, borderColor: colors.outlineVariant, borderWidth: 1, borderRadius: shape.medium, paddingVertical: 0, maxWidth: width - 2 * spacing.sm },
        floatingShadow(theme, 2),
      ]}
    >
      <View ref={body} testID={testID} role="dialog" accessibilityLabel={label} tabIndex={-1} style={{ width: panel }}>
        <ScrollView style={{ maxHeight: room }} contentContainerStyle={{ padding: spacing.md, gap: spacing.sm }}>
          {children}
        </ScrollView>
      </View>
    </Menu>
  );
}
