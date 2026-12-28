// A visible keyboard focus ring (FR-019) that does not depend on the host's `:focus-visible`.
// An outline takes no room: around a control that fills a bar, a row or a card it is cut off, so
// such a control draws its ring `inset`, just inside its own edge.
import { useState } from "react";
import type { ViewStyle } from "react-native";

export function useFocusRing(color: string, inset = false): { style: ViewStyle | null; onFocus: () => void; onBlur: () => void } {
  const [focused, setFocused] = useState(false);
  return {
    style: focused ? ({ outlineWidth: 2, outlineStyle: "solid", outlineColor: color, outlineOffset: inset ? -2 : 2 } as ViewStyle) : null,
    onFocus: () => setFocused(true),
    onBlur: () => setFocused(false),
  };
}
