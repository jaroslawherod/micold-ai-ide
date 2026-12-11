// Block markdown tokens as RN `View`s and Paper `Text` (#2377 FR-001 to FR-004, FR-007, FR-011).
// Containers nest at most MAX_DEPTH deep; deeper content shows as its source text, so a hostile
// message cannot blow the stack. Wide tables and code scroll sideways instead of widening the page.
import React from "react";
import type { Token, Tokens } from "marked";
import { ScrollView, StyleSheet, View } from "react-native";
import { Text } from "react-native-paper";
import { monoFamily } from "../../platform/fonts";
import { shape, spacing } from "../../theme/tokens.generated";
import { inlineNodes, plainText, type InlineContext } from "./inline";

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

function Plain({ text, ctx }: { text: string; ctx: InlineContext }) {
  return (
    <Text variant="bodyMedium" selectable style={{ color: ctx.theme.colors.onSurface }}>
      {text}
    </Text>
  );
}

export function renderBlock(token: Token, ctx: InlineContext, depth: number, key: string): React.ReactNode {
  const { theme } = ctx;
  const body = { color: theme.colors.onSurface };
  switch (token.type) {
    case "heading": {
      const heading = token as Tokens.Heading;
      return (
        <Text key={key} variant={heading.depth <= 2 ? "titleMedium" : "titleSmall"} accessibilityRole="header" selectable style={body}>
          {inlineNodes(heading.tokens, ctx)}
        </Text>
      );
    }
    case "paragraph":
    case "text": {
      const para = token as Tokens.Paragraph | Tokens.Text;
      return (
        <Text key={key} variant="bodyMedium" selectable style={body}>
          {para.tokens?.length ? inlineNodes(para.tokens, ctx) : para.text}
        </Text>
      );
    }
    case "space":
    case "def":
    case "checkbox":
      return null;
    case "code":
      return (
        <ScrollView key={key} horizontal style={{ borderRadius: shape.small }}>
          <Text testID="md-code-block" selectable style={{ fontFamily: monoFamily, color: theme.colors.onSurface, backgroundColor: theme.colors.surfaceVariant, padding: spacing.sm }}>
            {(token as Tokens.Code).text}
          </Text>
        </ScrollView>
      );
    case "hr":
      return <View key={key} testID="md-hr" style={{ height: StyleSheet.hairlineWidth, backgroundColor: theme.colors.outlineVariant, marginVertical: spacing.xs }} />;
    case "blockquote":
      if (depth >= MAX_DEPTH) return <Plain key={key} text={trimEnd(token.raw)} ctx={ctx} />;
      return (
        <View key={key} testID="md-blockquote" style={{ borderStartWidth: 3, borderStartColor: theme.colors.outlineVariant, paddingStart: spacing.sm, gap: spacing.xs }}>
          {renderBlocks((token as Tokens.Blockquote).tokens, ctx, depth + 1)}
        </View>
      );
    case "list":
      if (depth >= MAX_DEPTH) return <Plain key={key} text={trimEnd(token.raw)} ctx={ctx} />;
      return <List key={key} list={token as Tokens.List} ctx={ctx} depth={depth + 1} />;
    case "table":
      return <Table key={key} table={token as Tokens.Table} ctx={ctx} />;
    default:
      // `html` blocks and anything unknown: the source as written.
      return <Plain key={key} text={trimEnd(token.raw)} ctx={ctx} />;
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
  const { theme } = ctx;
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
                <Text variant="bodyMedium" accessibilityRole="checkbox" accessibilityState={{ checked: !!item.checked }} {...{ focusable: false }} selectable style={{ color: theme.colors.onSurface }}>
                  {item.checked ? "☑" : "☐"}
                </Text>
              ) : (
                <Text variant="bodyMedium" selectable style={{ color: theme.colors.onSurface }}>
                  {`${marker(list, i)} `}
                </Text>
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
    <ScrollView horizontal>
      <View testID="md-table" style={border}>
        {rows.map((row, r) => (
          <View key={r} testID="md-table-row" style={{ flexDirection: "row", backgroundColor: r === 0 ? theme.colors.surfaceVariant : undefined }}>
            {row.map((cell, c) => (
              <View key={c} style={[border, { width: widths[c], padding: spacing.xs }]}>
                <Text variant="bodyMedium" selectable style={{ color: theme.colors.onSurface, fontWeight: r === 0 ? "bold" : undefined, textAlign: cell.align ?? undefined }}>
                  {inlineNodes(cell.tokens, ctx)}
                </Text>
              </View>
            ))}
          </View>
        ))}
      </View>
    </ScrollView>
  );
}
