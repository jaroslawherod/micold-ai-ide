// The kit's popover (3069, R-MENU-1's surface): free content in a panel beside its anchor, a labelled
// dialog. Escape or an outside press closes it and puts the keyboard back on the anchor; a new `subject`
// closes it, so it never shows another's content. Mounted only while open, as AppMenu is. Its children
// take plain props: the portal it renders into has no translator, API or snapshot. Paper measures it once,
// so it is kept in the window here: from the lower half it stands on its anchor and grows upwards, from
// the upper half it scrolls in the room under its anchor. A resize of the window closes it.
import React, { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { ScrollView, useWindowDimensions, View, type ViewStyle } from "react-native";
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

/** Closes the popover around the caller; nothing outside one. Provided inside the portal, which keeps no outer context. */
const Close = createContext<() => void>(() => {});
export const usePopoverClose = () => useContext(Close);

// React Native's types have no `fixed`; react-native-web does.
const FIXED = { position: "fixed" } as unknown as ViewStyle;

export function AppPopover({ label, subject, anchor, children, testID }: AppPopoverProps) {
  const theme = useTheme<AppTheme>();
  const { colors, extraColors } = theme;
  const { width, height } = useWindowDimensions();
  const { open, setOpen, anchorRef } = useMenuOverlay<React.ComponentRef<typeof View>>();
  const body = useRef<React.ComponentRef<typeof View>>(null);
  const shown = useRef(subject);
  // Stable: Paper takes its resize listener away when this changes, and adds none again.
  const close = useCallback(() => setOpen(false), [setOpen]);
  /** Where the anchor's top, foot, left and right edges are. */
  const [at, setAt] = useState({ top: 0, foot: 0, start: 0, end: 0 });
  // Once open: Paper wraps the anchor, so the node from before the press is gone.
  useEffect(() => {
    if (open) anchorRef.current?.measureInWindow?.((x, y, w, h) => setAt({ top: y, foot: y + h, start: x, end: x + w }));
  }, [open, height, anchorRef]);
  const low = at.foot > height / 2;
  const room = Math.min(height * 0.7, (low ? at.top : height - at.foot) - 2 * spacing.sm);
  // Paper ends the panel where its anchor ends when it has no room to the right of the anchor's left edge: it is
  // then no wider than the side that has more room. Paper counts the panel's 1px border on each side.
  const wide = Math.min(POPOVER_WIDTH, width - 2 * spacing.sm);
  const tight = at.end > 0 && at.start + wide > width - spacing.sm - 2;
  const panel = tight ? Math.min(wide, Math.max(width - at.start, at.end) - spacing.sm - 2) : wide;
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
      // Fixed: Paper opens a panel that ends at its button from a wrapper shifted right by half its width,
      // which would widen the page for those frames (#3307). It places the panel in window coordinates anyway.
      style={[FIXED, low ? { top: "auto" as const, bottom: height - at.top + spacing.sm } : null]}
      contentStyle={[
        { backgroundColor: extraColors.surfaceContainerLow, borderColor: colors.outlineVariant, borderWidth: 1, borderRadius: shape.medium, paddingVertical: 0, maxWidth: width - 2 * spacing.sm },
        floatingShadow(theme, 2),
      ]}
    >
      <View ref={body} testID={testID} role="dialog" accessibilityLabel={label} tabIndex={-1} style={{ width: panel }}>
        <ScrollView style={{ maxHeight: room }} contentContainerStyle={{ padding: spacing.md, gap: spacing.sm }}>
          <Close.Provider value={close}>{children}</Close.Provider>
        </ScrollView>
      </View>
    </Menu>
  );
}
