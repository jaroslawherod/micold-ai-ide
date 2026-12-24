// A plain tooltip (2174 FR-017, FR-039, contracts/client-ui.md): shows `title` beside its child on
// hover, on keyboard focus and on a long press, in the Paper portal above everything else. Paper's own
// Tooltip shows on hover and long press only, not on focus. The child must take Pressable's
// `onHoverIn`/`onHoverOut`, `onFocus`/`onBlur` and `onLongPress`; its own handlers still run.
import React, { cloneElement, useEffect, useRef, useState, type ReactElement } from "react";
import { useWindowDimensions, View, type LayoutChangeEvent } from "react-native";
import { Portal, Text, useTheme } from "react-native-paper";
import { shape, spacing } from "../theme/tokens.generated";

type Handler = ((e: unknown) => void) | undefined;
interface AnchorProps {
  onHoverIn?: Handler;
  onHoverOut?: Handler;
  onFocus?: Handler;
  onBlur?: Handler;
  onLongPress?: Handler;
}

export interface TooltipProps {
  title: string;
  children: ReactElement<AnchorProps>;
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

export function Tooltip({ title, children }: TooltipProps) {
  const theme = useTheme();
  const win = useWindowDimensions();
  const anchor = useRef<React.ComponentRef<typeof View>>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const [shown, setShown] = useState(false);
  const [box, setBox] = useState<Box | null>(null);
  const [tipWidth, setTipWidth] = useState(0);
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
  const chain = (own: Handler, mine: () => void) => (e: unknown) => {
    mine();
    own?.(e);
  };
  const p = children.props;
  const child = cloneElement(children, {
    onHoverIn: chain(p.onHoverIn, show),
    onHoverOut: chain(p.onHoverOut, hide),
    onFocus: chain(p.onFocus, show),
    onBlur: chain(p.onBlur, hide),
    onLongPress: chain(p.onLongPress, () => {
      show();
      timer.current = setTimeout(hide, TOUCH_SHOW_MS);
    }),
  });
  // Below the anchor, centred on it, kept inside the window; above it when there is no room below.
  const placed = box !== null && tipWidth > 0;
  const centre = box ? box.x + box.width / 2 - tipWidth / 2 : 0;
  const start = Math.max(EDGE, Math.min(centre, win.width - tipWidth - EDGE));
  const below = box ? box.y + box.height + GAP : 0;
  const top = box && below + 32 > win.height ? box.y - GAP - 32 : below;
  return (
    <>
      <View ref={anchor} collapsable={false}>
        {child}
      </View>
      {shown ? (
        <Portal>
          <View
            testID="tooltip"
            pointerEvents="none"
            onLayout={(e: LayoutChangeEvent) => setTipWidth(e.nativeEvent.layout.width)}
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
              borderRadius: shape.extraSmall,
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
