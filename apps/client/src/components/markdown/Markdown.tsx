// The shared markdown renderer (#2377; contract: specs/2377-markdown-session-view/contracts/
// markdown-component.md). Agent text, the user's own messages and a plan are untrusted: `marked`
// lexes them, and our own components render the tokens. No HTML is built or interpreted, no `href`
// is set and no image is fetched.
import React, { useMemo } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { renderBlocks } from "./blocks";
import { lexSafely } from "./lex";

export interface MarkdownProps {
  /** Untrusted markdown: agent text, a user message or a plan. */
  source: string;
  testID?: string;
}

export const Markdown = React.memo(function Markdown({ source, testID }: MarkdownProps) {
  const theme = useTheme();
  const t = useT();
  const tokens = useMemo(() => lexSafely(source).filter((token) => token.type !== "space"), [source]);
  if (tokens.length === 0) return null;
  return (
    <View testID={testID} style={{ gap: spacing.xs }}>
      {renderBlocks(tokens, { theme, t }, 0)}
    </View>
  );
});
