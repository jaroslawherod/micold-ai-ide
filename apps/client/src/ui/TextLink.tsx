// A link written as plain text (#1952, #2816): focusable and read as a link; the caller says where it goes.
import React from "react";
import { Pressable, type GestureResponderEvent } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";

export interface TextLinkProps {
  /** The link's text, already translated. */
  label: string;
  /** The address: on the web the link is an anchor, so that Enter follows it. */
  href: string;
  /** Goes there. */
  onPress(): void;
  testID?: string;
}

export function TextLink({ label, href, onPress, testID }: TextLinkProps) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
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
      style={[{ alignSelf: "flex-start" }, ring.style]}
    >
      <Text variant="bodySmall" style={{ color: theme.colors.primary, textDecorationLine: "underline" }}>
        {label}
      </Text>
    </Pressable>
  );
}
