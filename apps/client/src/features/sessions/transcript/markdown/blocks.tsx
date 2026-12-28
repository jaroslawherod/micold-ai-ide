// Block markdown tokens as RN `View`s and the kit's `AppText` (#2377 FR-001 to FR-004, FR-007, FR-011).
// Containers nest at most MAX_DEPTH deep; deeper content shows as its source text, so a hostile
// message cannot blow the stack. Prose keeps a readable width; tables and code take the width they
// are given (3069 FR-201) and scroll sideways instead of widening the page.
import React from "react";
import type { Token, Tokens } from "marked";
import { ScrollView, StyleSheet, View } from "react-native";
import { COLUMN_WIDTH } from "../../../../theme/layout";
import { spacing } from "../../../../theme/tokens.generated";
import { AppSpan, AppText } from "../../../../ui";
import { CodeBlock } from "./CodeBlock";
import { inlineNodes, plainText, type InlineContext } from "./inline";
import { isFenceClosed } from "./lex";

/** Nested containers (quotes, lists) rendered before the rest shows as plain source (plan, *Never throw*). */
export const MAX_DEPTH = 32;

/** Approximate width of one character of body text, to size table columns. */
const CHAR_WIDTH = 8;
const MIN_COLUMN = 48;
const MAX_COLUMN = 320;
const INDENT = spacing.lg;

const trimEnd = (raw: string) => raw.replace(/\s+$/, "");

/** Renders block tokens in order; `depth` counts the containers around them. */
export function renderBlocks(tokens: Token[], ctx: InlineContext, depth: number, prefix = ""): React.ReactNode[] {
  return tokens.filter((t) => t.type !== "space").map((t, i) => renderBlock(t, ctx, depth, `${prefix}${i}`));
}

function Plain({ text }: { text: string }) {
  return (
    <AppText role="bodyLarge" selectable>
      {text}
    </AppText>
  );
}

/** Text at its readable width, start-aligned. */
export function Prose({ children, testID }: { children: React.ReactNode; testID?: string }) {
  return (
    <View testID={testID} style={{ maxWidth: COLUMN_WIDTH }}>
      {children}
    </View>
  );
}

/** Whether a block holds a table or a code block, which take the whole width also inside a list or quote. */
function holdsWide(token: Token): boolean {
  if (token.type === "table" || token.type === "code") return true;
  const inner = token.type === "list" ? (token as Tokens.List).items : ((token as { tokens?: Token[] }).tokens ?? []);
  return inner.some(holdsWide);
}

export function renderBlock(token: Token, ctx: InlineContext, depth: number, key: string): React.ReactNode {
  const block = blockOf(token, ctx, depth, key);
  if (block === null || holdsWide(token)) return block;
  return (
    <Prose key={key} {...(depth === 0 ? { testID: "md-prose" } : {})}>
      {block}
    </Prose>
  );
}

function blockOf(token: Token, ctx: InlineContext, depth: number, key: string): React.ReactNode {
  const { theme } = ctx;
  switch (token.type) {
    case "heading": {
      const heading = token as Tokens.Heading;
      return (
        <AppText key={key} role="heading" selectable>
          {inlineNodes(heading.tokens, ctx)}
        </AppText>
      );
    }
    case "paragraph":
    case "text": {
      const para = token as Tokens.Paragraph | Tokens.Text;
      return (
        <AppText key={key} role="bodyLarge" selectable>
          {para.tokens?.length ? inlineNodes(para.tokens, ctx) : para.text}
        </AppText>
      );
    }
    case "space":
    case "def":
    case "checkbox":
      return null;
    case "code": {
      const code = token as Tokens.Code;
      const lang = code.lang?.trim().split(/\s+/)[0]?.toLowerCase() || undefined;
      return <CodeBlock key={key} text={code.text} lang={lang} closed={isFenceClosed(code.raw)} />;
    }
    case "hr":
      return <View key={key} testID="md-hr" style={{ height: StyleSheet.hairlineWidth, backgroundColor: theme.colors.outlineVariant, marginVertical: spacing.xs }} />;
    case "blockquote":
      if (depth >= MAX_DEPTH) return <Plain key={key} text={trimEnd(token.raw)} />;
      return (
        <View key={key} testID="md-blockquote" style={{ borderStartWidth: 3, borderStartColor: theme.colors.outlineVariant, paddingStart: spacing.sm, gap: spacing.xs }}>
          {renderBlocks((token as Tokens.Blockquote).tokens, ctx, depth + 1)}
        </View>
      );
    case "list":
      if (depth >= MAX_DEPTH) return <Plain key={key} text={trimEnd(token.raw)} />;
      return <List key={key} list={token as Tokens.List} ctx={ctx} depth={depth + 1} />;
    case "table":
      return <Table key={key} table={token as Tokens.Table} ctx={ctx} />;
    default:
      // `html` blocks and anything unknown: the source as written.
      return <Plain key={key} text={trimEnd(token.raw)} />;
  }
}

/** The marker of item `index`: the bullet, or the number from the list's start with its delimiter. */
function marker(list: Tokens.List, index: number): string {
  if (!list.ordered) return "•";
  const start = typeof list.start === "number" ? list.start : 1;
  const delimiter = /^\s*\d+\)/.test(list.items[index]?.raw ?? "") ? ")" : ".";
  return `${start + index}${delimiter}`;
}

function List({ list, ctx, depth }: { list: Tokens.List; ctx: InlineContext; depth: number }) {
  return (
    <View style={{ gap: spacing.xs }}>
      {list.items.map((item, i) => {
        // The item's own lines sit beside its marker; from its first nested list on, the rest
        // goes below, indented.
        const split = item.tokens.findIndex((t) => t.type === "list");
        const own = split < 0 ? item.tokens : item.tokens.slice(0, split);
        const rest = split < 0 ? [] : item.tokens.slice(split);
        return (
          <View key={i} style={{ gap: spacing.xs }}>
            <View testID="md-list-item" style={{ flexDirection: "row", gap: spacing.xs }}>
              {item.task ? (
                <View accessible focusable={false} accessibilityRole="checkbox" accessibilityState={{ checked: !!item.checked }}>
                  <AppText role="bodyLarge" selectable>
                    {item.checked ? "☑" : "☐"}
                  </AppText>
                </View>
              ) : (
                <AppText role="bodyLarge" selectable>
                  {`${marker(list, i)} `}
                </AppText>
              )}
              <View style={{ flex: 1, minWidth: 0, gap: spacing.xs }}>{renderBlocks(own, ctx, depth)}</View>
            </View>
            {rest.length ? (
              <View testID="md-list-nested" style={{ paddingStart: INDENT, gap: spacing.xs }}>
                {renderBlocks(rest, ctx, depth)}
              </View>
            ) : null}
          </View>
        );
      })}
    </View>
  );
}

function Table({ table, ctx }: { table: Tokens.Table; ctx: InlineContext }) {
  const { theme } = ctx;
  const rows = [table.header, ...table.rows];
  const widths = table.header.map((_, c) => {
    const chars = Math.max(...rows.map((r) => plainText(r[c]?.tokens).length));
    return Math.min(MAX_COLUMN, Math.max(MIN_COLUMN, chars * CHAR_WIDTH + 2 * spacing.sm));
  });
  const border = { borderColor: theme.colors.outlineVariant, borderWidth: StyleSheet.hairlineWidth };
  return (
    // The columns share what the pane has beyond their own widths.
    <ScrollView horizontal contentContainerStyle={{ flexGrow: 1 }}>
      <View testID="md-table" style={[border, { flexGrow: 1 }]}>
        {rows.map((row, r) => (
          <View key={r} testID="md-table-row" style={{ flexDirection: "row", backgroundColor: r === 0 ? theme.colors.surfaceVariant : undefined }}>
            {row.map((cell, c) => (
              <View key={c} style={[border, { width: widths[c], flexGrow: widths[c], padding: spacing.xs }]}>
                <AppText selectable {...(cell.align ? { align: cell.align } : {})}>
                  {r === 0 ? <AppSpan bold>{inlineNodes(cell.tokens, ctx)}</AppSpan> : inlineNodes(cell.tokens, ctx)}
                </AppText>
              </View>
            ))}
          </View>
        ))}
      </View>
    </ScrollView>
  );
}
