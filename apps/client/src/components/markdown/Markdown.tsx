// The shared markdown renderer (#2377; contract: specs/2377-markdown-session-view/contracts/
// markdown-component.md). Agent text, the user's own messages and a plan are untrusted: `marked`
// lexes them, and our own components render the tokens. No HTML is built or interpreted, no `href`
// is set and no image is fetched.
import React, { useMemo } from "react";
import type { Token } from "marked";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { renderBlock } from "./blocks";
import { blockKey, lexSafely, refsKey, trimStreamingTail } from "./lex";

export interface MarkdownProps {
  /** Untrusted markdown: agent text, a user message or a plan. */
  source: string;
  /**
   * The text will not grow (a user message, a plan): no possible fence start is held back from its
   * last line. Otherwise the last line is trimmed as a streaming tail (research R1).
   */
  final?: boolean;
  testID?: string;
}

interface BlockProps {
  token: Token;
  index: number;
  /** The message's reference definitions: a later `[x]: url` line changes an earlier block's links. */
  refs: string;
}

/**
 * One top-level block. While a message streams, a complete block keeps its `blockKey` and so is
 * neither re-rendered nor remounted (FR-008, research R4).
 */
const Block = React.memo(
  function Block({ token, index }: BlockProps) {
    const theme = useTheme();
    const t = useT();
    return <>{renderBlock(token, { theme, t }, 0, String(index))}</>;
  },
  (a, b) => a.index === b.index && a.refs === b.refs && blockKey(a.token) === blockKey(b.token),
);

export const Markdown = React.memo(function Markdown({ source, final = false, testID }: MarkdownProps) {
  const { tokens, refs } = useMemo(() => {
    const lexed = lexSafely(final ? source : trimStreamingTail(source));
    return { tokens: lexed.filter((token) => token.type !== "space"), refs: refsKey(lexed.links) };
  }, [source, final]);
  if (tokens.length === 0) return null;
  return (
    <View testID={testID} style={{ gap: spacing.xs }}>
      {tokens.map((token, i) => (
        <Block key={i} token={token} index={i} refs={refs} />
      ))}
    </View>
  );
});
