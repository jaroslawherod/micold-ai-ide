// A plain tooltip (2174 FR-017, FR-039, contracts/client-ui.md): shows `title` beside its child on
// hover, on keyboard focus and on a long press, in the Paper portal above everything else. Paper's own
// Tooltip shows on hover and long press only, not on focus. The child must take Pressable's
// `onHoverIn`/`onHoverOut`, `onFocus`/`onBlur` and `onLongPress`; its own handlers still run. With `press`
// (#3030) a press keeps the tip until a second press, a press elsewhere, Escape or the focus leaving: it is how a
// touch user reads it. A child that goes off takes its tip with it: a browser tells no blur of it.
import React, { cloneElement, useEffect, useRef, useState, type ReactElement } from "react";
import { useWindowDimensions, View, type LayoutChangeEvent } from "react-native";
import { Portal, Text, useTheme } from "react-native-paper";
import { push, type OverlayEntry } from "../platform/dialogStack";
import { shape, spacing } from "../theme/tokens.generated";

type Handler = ((e: unknown) => void) | undefined;
interface AnchorProps {
  onHoverIn?: Handler;
  onHoverOut?: Handler;
  onFocus?: Handler;
  onBlur?: Handler;
  onLongPress?: Handler;
  onPress?: Handler;
  disabled?: boolean | null;
}

export interface TooltipProps {
  title: string;
  children: ReactElement<AnchorProps>;
  /** A press on the child shows the tip and keeps it. */
  press?: boolean;
  /** The child may be narrower than its content: it is cut at the width its row leaves. */
  fit?: boolean;
}

/** How long a tooltip shown by a long press stays, in ms (MD3 plain tooltip). */
const TOUCH_SHOW_MS = 1500;
const GAP = spacing.xs;
const EDGE = spacing.sm;

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Below the anchor, centred on it, kept inside the window; above it when there is no room below. One
 * too high for both starts at the window's top, so that its first lines are always there. */
export function tipPlace(anchor: Box, tip: { width: number; height: number }, win: { width: number; height: number }): { top: number; start: number } {
  const below = anchor.y + anchor.height + GAP;
  return {
    top: below + tip.height > win.height ? Math.max(EDGE, anchor.y - GAP - tip.height) : below,
    start: Math.max(EDGE, Math.min(anchor.x + anchor.width / 2 - tip.width / 2, win.width - tip.width - EDGE)),
  };
}

const FIT = { flexShrink: 1, minWidth: 0, maxWidth: "100%" } as const;

export function Tooltip({ title, children, press = false, fit = false }: TooltipProps) {
  const theme = useTheme();
  const win = useWindowDimensions();
  const anchor = useRef<React.ComponentRef<typeof View>>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const [shown, setShown] = useState(false);
  const [box, setBox] = useState<Box | null>(null);
  const [tip, setTip] = useState({ width: 0, height: 0 });
  // Kept by a press: the pointer leaving does not take it. The focus leaving does: while it is kept it is an open
  // overlay, which holds back the global shortcuts. The ref beside it is for the leaving,
  // whose handler react-native-web keeps from when the pointer came.
  const [kept, setKept] = useState(false);
  const keeps = useRef(false);
  const keep = (on: boolean) => {
    keeps.current = on;
    setKept(on);
  };
  useEffect(() => () => clearTimeout(timer.current), []);
  const show = () => {
    clearTimeout(timer.current);
    setShown(true);
    anchor.current?.measureInWindow?.((x, y, width, height) => setBox({ x, y, width, height }));
  };
  const hide = () => {
    clearTimeout(timer.current);
    setShown(false);
  };
  const leave = () => {
    if (!keeps.current) hide();
  };
  const release = () => {
    keep(false);
    hide();
  };
  const entry = useRef<OverlayEntry>({ onDismiss: release });
  entry.current.onDismiss = release;
  useEffect(() => {
    if (!kept) return undefined;
    const remove = push(entry.current);
    const elsewhere = (e: Event) => {
      if (!(anchor.current as unknown as Node | null)?.contains?.(e.target as Node)) entry.current.onDismiss();
    };
    if (typeof document !== "undefined") document.addEventListener("pointerdown", elsewhere, true);
    return () => {
      remove();
      if (typeof document !== "undefined") document.removeEventListener("pointerdown", elsewhere, true);
    };
  }, [kept]);
  const chain = (own: Handler, mine: () => void) => (e: unknown) => {
    mine();
    own?.(e);
  };
  const p = children.props;
  const off = p.disabled === true;
  useEffect(() => {
    if (off) entry.current.onDismiss();
  }, [off]);
  const child = cloneElement(children, {
    onHoverIn: chain(p.onHoverIn, show),
    onHoverOut: chain(p.onHoverOut, leave),
    onFocus: chain(p.onFocus, show),
    onBlur: chain(p.onBlur, release),
    onLongPress: chain(p.onLongPress, () => {
      show();
      if (!keeps.current) timer.current = setTimeout(hide, TOUCH_SHOW_MS);
    }),
    ...(press
      ? {
          onPress: chain(p.onPress, () => {
            if (keeps.current) return release();
            keep(true);
            show();
          }),
        }
      : {}),
  });
  const placed = box !== null && tip.width > 0;
  // Until it is measured the tip waits, unseen, at the window's corner: by its button it could reach past
  // the window and scroll the page, and would be measured in the room right of the button only (#3184).
  const { top, start } = placed ? tipPlace(box, tip, win) : { top: 0, start: 0 };
  return (
    <>
      <View ref={anchor} collapsable={false} style={fit ? FIT : undefined}>
        {child}
      </View>
      {shown ? (
        <Portal>
          <View
            testID="tooltip"
            pointerEvents="none"
            onLayout={(e: LayoutChangeEvent) => setTip({ width: e.nativeEvent.layout.width, height: e.nativeEvent.layout.height })}
            style={{
              position: "absolute",
              top,
              start,
              opacity: placed ? 1 : 0,
              maxWidth: 320,
              minHeight: 24,
              justifyContent: "center",
              paddingHorizontal: spacing.sm,
              paddingVertical: spacing.xs,
              borderRadius: shape.small,
              backgroundColor: theme.colors.inverseSurface,
            }}
          >
            <Text variant="bodySmall" style={{ color: theme.colors.inverseOnSurface }}>
              {title}
            </Text>
          </View>
        </Portal>
      ) : null}
    </>
  );
}
