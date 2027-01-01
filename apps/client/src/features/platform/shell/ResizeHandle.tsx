// A resizable panel's edge (2174 FR-026, US7 scenarios 1–2, contracts/client-ui.md ResizeHandle): a
// vertical separator on the panel's end edge (the navigation drawer) or start edge (the desk's right
// column). A pointer drags it (captured); Left and Right change the value by `step`, following the edge,
// mirrored right to left; Home and End go to the bounds; with `onReset`, Enter and a double click reset.
// `onChange` follows the drag, `onCommit` fires on release and on each key.
import React, { useRef } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { useFocusRing } from "../../../platform/focusRing";
import { useIsRtl } from "../../../platform/direction";

export interface ResizeHandleProps {
  value: number;
  min: number;
  max: number;
  onChange(value: number): void;
  onCommit(value: number): void;
  /** Goes back to the default width. */
  onReset?(): void;
  /** Which edge of the panel this is; toward the start of a `start` edge is wider. */
  edge?: "start" | "end";
  /** The separator's accessible name. */
  label: string;
  /** Pixels per Left or Right. */
  step?: number;
  rtl?: boolean;
  testID?: string;
}

/** The handle's width, in px, centred on the edge. */
const GRIP = 8;

export function ResizeHandle({ value, min, max, onChange, onCommit, onReset, edge = "end", label, step = 16, rtl: rtlProp, testID = "drawer-resize" }: ResizeHandleProps) {
  const documentRtl = useIsRtl();
  const rtl = rtlProp ?? documentRtl;
  const theme = useTheme();
  // Whether wider is toward the left of the screen.
  const leftward = rtl !== (edge === "start");
  const ring = useFocusRing(theme.colors.primary, true);
  const clamp = (v: number) => Math.min(max, Math.max(min, Math.round(v)));
  // A drag under way: where the pointer and the value started, and the value shown now. The pointer is
  // captured, so no scroll view under it can take the drag over (a PanResponder lost it to them).
  const drag = useRef<{ x: number; from: number; at: number } | undefined>(undefined);
  type Pointer = { button: number; pointerId: number; clientX: number; currentTarget: unknown; preventDefault(): void };
  // A double click that ends a drag is not a reset.
  const dragged = useRef(false);
  const onPointerDown = (e: Pointer) => {
    if (e.button !== 0) return;
    (e.currentTarget as { setPointerCapture?: (id: number) => void }).setPointerCapture?.(e.pointerId);
    e.preventDefault();
    drag.current = { x: e.clientX, from: value, at: value };
  };
  const onPointerMove = (e: Pointer) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.x;
    const next = clamp(d.from + (leftward ? -dx : dx));
    if (next === d.at) return;
    d.at = next;
    onChange(next);
  };
  const onPointerUp = () => {
    const d = drag.current;
    if (!d) return;
    drag.current = undefined;
    dragged.current = d.at !== d.from;
    onCommit(d.at);
  };
  type Key = { key: string; altKey?: boolean; ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean; preventDefault?: () => void };
  const onKeyDown = (e: Key) => {
    // Alt+Left is the browser's Back, and so on: a modified key is not the handle's.
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const key = e.key;
    if (key === "Enter" && onReset) {
      e.preventDefault?.();
      onReset();
      return;
    }
    const wider = leftward ? "ArrowLeft" : "ArrowRight";
    const narrower = leftward ? "ArrowRight" : "ArrowLeft";
    const next = key === wider ? value + step : key === narrower ? value - step : key === "Home" ? min : key === "End" ? max : undefined;
    if (next === undefined) return;
    e.preventDefault?.();
    const v = clamp(next);
    onChange(v);
    onCommit(v);
  };
  // react-native-web forwards no `dblclick`: a click's count says it.
  const onClick = (e: { detail?: number; nativeEvent?: { detail?: number } }) => {
    if ((e.detail ?? e.nativeEvent?.detail) === 2 && !dragged.current) onReset?.();
  };
  return (
    <View
      testID={testID}
      role="separator"
      aria-orientation="vertical"
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-label={label}
      accessibilityLabel={label}
      focusable
      tabIndex={0}
      {...({ onKeyDown, onPointerDown, onPointerMove, onPointerUp, onPointerCancel: onPointerUp, onClick } as object)}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[{ position: "absolute", top: 0, bottom: 0, [edge]: -GRIP / 2, width: GRIP, zIndex: 1, cursor: "col-resize", touchAction: "none" } as object, ring.style]}
    />
  );
}
