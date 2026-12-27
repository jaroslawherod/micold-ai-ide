// A run of text inside an AppText (#2381 M5.3): emphasis, inline code or a link of a rendered message.
// It is React Native's own Text, which keeps the font, size and colour of the text around it; Paper's
// resets them. It adds only what it is asked for.
import React, { type ReactNode } from "react";
import { Text } from "react-native";
import { useTheme } from "react-native-paper";
import { monoFamily } from "../platform/fonts";
import { typeScale } from "../theme/tokens.generated";

export interface AppSpanProps {
  children: ReactNode;
  bold?: boolean;
  italic?: boolean;
  strike?: boolean;
  /** Inline code (R-TYPE-3): mono at the `bodySmall` size on the subtle surface. */
  code?: boolean;
  /** A link: the accent, underlined; opened by a press or Enter. */
  link?: { onPress(): void; label?: string };
  testID?: string;
}

export function AppSpan({ children, bold, italic, strike, code, link, testID }: AppSpanProps) {
  const { colors } = useTheme();
  // A focused link opens on Enter too: react-native-web makes it focusable, but a span with no
  // `href` gets no click from the keyboard.
  const onKeyDown = (e: { key: string; preventDefault: () => void }) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    link?.onPress();
  };
  const pressable = link ? { accessibilityRole: "link" as const, accessibilityLabel: link.label, onPress: link.onPress, onKeyDown } : {};
  return (
    <Text
      testID={testID}
      selectable
      style={{
        ...(bold ? { fontWeight: "bold" } : {}),
        ...(italic ? { fontStyle: "italic" } : {}),
        ...(strike ? { textDecorationLine: "line-through" } : {}),
        ...(code ? { fontFamily: monoFamily, fontSize: typeScale.bodySmall.size, backgroundColor: colors.surfaceVariant } : {}),
        ...(link ? { color: colors.primary, textDecorationLine: "underline" } : {}),
      }}
      {...pressable}
    >
      {children}
    </Text>
  );
}
