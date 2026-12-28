// The shared markdown renderer (#2377; contract: specs/2377-markdown-session-view/contracts/
// markdown-component.md). Agent text, the user's own messages and a plan are untrusted: `marked`
// lexes them, and our own components render the tokens. No HTML is built or interpreted, no `href`
// is set and no image is fetched. Between its first and last parts, a long message shows its source
// as written until that part is scrolled to (#2557).
import React, { useMemo } from "react";
import type { Token } from "marked";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../../../i18n/IntlProvider";
import { spacing } from "../../../../theme/tokens.generated";
import { AppText } from "../../../../ui";
import { Deferred } from "../../../../ui/Deferred";
import { Prose, renderBlock } from "./blocks";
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

/** A long message is mounted in runs of blocks of about this much source (#2557)... */
const CHUNK_CHARS = 4_000;
/** ...and only this much of its start, and its last run's worth, before any of it is scrolled to. The
 *  end is where a new or streaming message is read, so it never shows as source first. */
const EAGER_CHARS = 12_000;
/** A run near the end this long (one huge block) waits to be scrolled to all the same (#2370). */
const EAGER_RUN_CHARS = 4 * CHUNK_CHARS;

interface Run {
  /** The index of its first block. */
  start: number;
  tokens: Token[];
  /** The source above it, in characters. */
  before: number;
}

/** `tokens` in runs of about `CHUNK_CHARS`. A run's blocks do not change once it is full, so a
 *  growing message keeps its earlier runs. */
function runs(tokens: Token[]): Run[] {
  const out: Run[] = [];
  let before = 0;
  let size = CHUNK_CHARS;
  tokens.forEach((token, i) => {
    if (size >= CHUNK_CHARS) {
      out.push({ start: i, tokens: [], before });
      size = 0;
    }
    out[out.length - 1]!.tokens.push(token);
    size += token.raw.length;
    before += token.raw.length;
  });
  return out;
}

/** A run not yet near the screen: its source as written. */
function Source({ tokens }: { tokens: Token[] }) {
  return (
    <Prose>
      <AppText testID="md-deferred" role="bodyLarge" selectable>
        {tokens.map((token) => token.raw).join("\n\n").replace(/\n{3,}/g, "\n\n")}
      </AppText>
    </Prose>
  );
}

export const Markdown = React.memo(function Markdown({ source, final = false, testID }: MarkdownProps) {
  const { tokens, refs } = useMemo(() => {
    const lexed = lexSafely(final ? source : trimStreamingTail(source));
    return { tokens: lexed.filter((token) => token.type !== "space"), refs: refsKey(lexed.links) };
  }, [source, final]);
  if (tokens.length === 0) return null;
  const length = tokens.reduce((chars, token) => chars + token.raw.length, 0);
  const tail = length - CHUNK_CHARS;
  const block = (token: Token, i: number) => <Block key={i} token={token} index={i} refs={refs} />;
  return (
    <View testID={testID} style={{ gap: spacing.sm }}>
      {runs(tokens).map((run, r, all) => {
        const blocks = () => run.tokens.map((token, i) => block(token, run.start + i));
        const end = all[r + 1]?.before ?? length;
        const eager = (all[r + 1]?.before ?? Infinity) > tail && end - run.before <= EAGER_RUN_CHARS;
        // The first runs are the message's own children, as a short message's blocks are.
        return run.before < EAGER_CHARS ? (
          <React.Fragment key={run.start}>{blocks()}</React.Fragment>
        ) : (
          <Deferred key={run.start} eager={eager} placeholder={<Source tokens={run.tokens} />}>
            {() => <View style={{ gap: spacing.sm }}>{blocks()}</View>}
          </Deferred>
        );
      })}
    </View>
  );
});
