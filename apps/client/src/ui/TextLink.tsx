// A link written as plain text (#1952, #2816): focusable and read as a link; the caller says where it goes.
import React from "react";
import { Pressable, useWindowDimensions, type GestureResponderEvent } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";
import { BREAKPOINT } from "../theme/layout";
import { TOUCH_TARGET } from "./IconAction";


export interface TextLinkProps {
  /** The link's text, already translated. */
  label: string;
  /** The address: on the web the link is an anchor, so that Enter follows it. */
  href: string;
  /** Goes there. */
  onPress(): void;
  testID?: string;
  /** The link is the title of what holds it: set in the title's size, with a touch target on a phone. */
  title?: boolean;
  /** The link has a row of its own: as wide as it, with a touch target's height. */
  row?: boolean;
}

export function TextLink({ label, href, onPress, testID, title = false, row = false }: TextLinkProps) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const phone = useWindowDimensions().width < BREAKPOINT;
  return (
    <Pressable
      accessibilityRole="link"
      accessibilityLabel={label}
      testID={testID}
      {...({ href } as object)}
      onPress={(event?: GestureResponderEvent) => {
        // The browser would load the page anew.
        event?.preventDefault?.();
        onPress();
      }}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[{ alignSelf: "flex-start", maxWidth: "100%" }, title && phone ? { minHeight: TOUCH_TARGET } : null, row ? { alignSelf: "stretch", justifyContent: "center", minHeight: TOUCH_TARGET } : null, ring.style]}
    >
      <Text variant={title ? "titleSmall" : "bodySmall"} style={{ color: theme.colors.primary, textDecorationLine: "underline" }}>
        {label}
      </Text>
    </Pressable>
  );
}
