// The MD3 modal navigation drawer (2174 FR-005, FR-043, contracts/client-ui.md ModalDrawer): below
// 600 px the navigation icon opens it at the start edge over a scrim, in place rather than in the Paper
// portal, so its contents keep the page's providers (translator, API, snapshot). It registers in the
// overlay stack, so Escape closes it, as a press on the scrim does. Open, it takes the keyboard
// (its first control) and keeps Tab inside; closed, it gives the keyboard back to `returnFocusTo`.
import React, { useEffect, useRef, type ReactNode, type RefObject } from "react";
import { Animated, Pressable, ScrollView, StyleSheet, View } from "react-native";
import { useTheme } from "react-native-paper";
import { isTop, push } from "../../../platform/dialogStack";
import type { AppTheme } from "../../../theme/buildTheme";
import { spacing } from "../../../theme/tokens.generated";
import { useIsRtl } from "../../../platform/direction";

/** The drawer's width, in px (MD3 modal drawer: 360 at most, short of the window's width). */
const MODAL_DRAWER_WIDTH = 320;

interface Focusable {
  focus?: () => void;
  querySelector?: (s: string) => Focusable | null;
  querySelectorAll?: (s: string) => ArrayLike<Focusable>;
}

export interface ModalDrawerProps {
  open: boolean;
  /** Escape, a press on the scrim, or the owner's own close. */
  onClose(): void;
  /** What takes the keyboard back when the drawer closes: the navigation icon. */
  returnFocusTo: RefObject<unknown>;
  /** The dialog's name. */
  label: string;
  /** Stays put under the scrolling contents. */
  footer?: ReactNode;
  children: ReactNode;
}

const FOCUSABLE = '[tabindex]:not([tabindex="-1"]), button:not([disabled]), input:not([disabled]), a[href]';

/** On the web: the element's own node or the focusable inside it (Paper's button container). */
function focusOf(target: unknown): Focusable | null {
  const node = target as Focusable | null;
  if (!node) return null;
  const own = node as Focusable & { matches?: (s: string) => boolean };
  if (own.matches?.("[tabindex]")) return own;
  return node.querySelector?.("[tabindex]") ?? node;
}

export function ModalDrawer({ open, onClose, returnFocusTo, label, footer, children }: ModalDrawerProps) {
  const theme = useTheme() as AppTheme;
  const rtl = useIsRtl();
  const panel = useRef<React.ComponentRef<typeof View>>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    if (!open) return;
    const entry = { onDismiss: () => close.current() };
    const off = push(entry);
    // The first destination takes the keyboard once the portal has laid the drawer out.
    const node = panel.current as unknown as Focusable | null;
    const first = () => node?.querySelectorAll?.(FOCUSABLE)?.[0]?.focus?.();
    const timer = setTimeout(first, 0);
    // Tab stays inside the drawer while it is open (FR-043).
    const trap = (e: KeyboardEvent) => {
      if (e.key !== "Tab" || !node?.querySelectorAll) return;
      // A dialog opened from the drawer keeps its own Tab order (review F2).
      if (!isTop(entry)) return;
      const all = Array.from(node.querySelectorAll(FOCUSABLE)) as unknown as Focusable[];
      if (all.length === 0) return;
      const active = document.activeElement as unknown as Focusable;
      const at = all.indexOf(active);
      const next = e.shiftKey ? (at <= 0 ? all.length - 1 : at - 1) : at === all.length - 1 || at < 0 ? 0 : at + 1;
      e.preventDefault();
      all[next]?.focus?.();
    };
    const web = typeof document !== "undefined" && typeof document.addEventListener === "function";
    if (web) document.addEventListener("keydown", trap, true);
    return () => {
      clearTimeout(timer);
      off();
      if (web) document.removeEventListener("keydown", trap, true);
      focusOf(returnFocusTo.current)?.focus?.();
    };
  }, [open, returnFocusTo]);
  // It slides in from the start edge (FR-005, T076).
  const slide = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    if (!open) return;
    slide.setValue(0);
    const run = Animated.timing(slide, { toValue: 1, duration: 200, useNativeDriver: false });
    run.start();
    return () => run.stop();
  }, [open, slide]);
  if (!open) return null;
  const from = (rtl ? 1 : -1) * MODAL_DRAWER_WIDTH;
  return (
    <View style={[StyleSheet.absoluteFill, { zIndex: 1 }]}>
      <Pressable
        testID="modal-drawer-scrim"
        focusable={false}
        importantForAccessibility="no"
        role="none"
        onPress={onClose}
        style={[StyleSheet.absoluteFill, { backgroundColor: theme.colors.backdrop }]}
      />
      <Animated.View
        ref={panel}
        testID="modal-drawer"
        role="dialog"
        aria-modal
        accessibilityLabel={label}
        style={{
          position: "absolute",
          top: 0,
          bottom: 0,
          start: 0,
          width: MODAL_DRAWER_WIDTH,
          maxWidth: "85%",
          backgroundColor: theme.extraColors.surfaceContainerLow,
          borderTopEndRadius: 16,
          borderBottomEndRadius: 16,
          transform: [{ translateX: slide.interpolate({ inputRange: [0, 1], outputRange: [from, 0] }) }],
        }}
      >
        <ScrollView testID="modal-drawer-body" style={{ flex: 1 }}>
          {children}
        </ScrollView>
        {footer ? <View style={{ padding: spacing.md }}>{footer}</View> : null}
      </Animated.View>
    </View>
  );
}
