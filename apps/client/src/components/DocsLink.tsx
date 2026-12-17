// A link into the published user guide (#1952 FR-007, FR-008): focusable, read as a link, opened
// in a new tab with no opener and no referrer (`openExternalLink`).
import React from "react";
import { Pressable } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";
import { openExternalLink } from "../platform/openLink";

export interface DocsLinkProps {
  /** The page to open. */
  url: string;
  /** The link's text, already translated. */
  label: string;
  testID?: string;
}

export function DocsLink({ url, label, testID }: DocsLinkProps) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  return (
    <Pressable
      accessibilityRole="link"
      accessibilityLabel={label}
      testID={testID}
      onPress={() => openExternalLink(url)}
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
