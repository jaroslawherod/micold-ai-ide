// 2377 T003: the renderer before #2377, kept as the SC-005 render-cost baseline (research R7). Not used by the app.
// The markdown an agent writes, rendered with the app's own text (#2061 T052): headings, fenced code
// blocks, list items, paragraphs, and **bold**, *italic* and `code` inline. Anything else stays as
// written. No HTML is interpreted and no link is followed, so agent text cannot run in the page.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { monoFamily as MONO } from "../../src/platform/fonts";
import { spacing } from "../../src/theme/tokens.generated";

export type Block =
  | { type: "heading"; level: number; text: string }
  | { type: "code"; text: string }
  | { type: "item"; marker: string; indent: number; text: string }
  | { type: "paragraph"; text: string };

/** Splits markdown into blocks; an unclosed fence runs to the end. */
export function parseBlocks(source: string): Block[] {
  const blocks: Block[] = [];
  const lines = source.split("\n");
  let para: string[] = [];
  const flush = () => {
    if (para.length) blocks.push({ type: "paragraph", text: para.join("\n") });
    para = [];
  };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    if (/^\s*```/.test(line)) {
      flush();
      const code: string[] = [];
      while (++i < lines.length && !/^\s*```/.test(lines[i]!)) code.push(lines[i]!);
      blocks.push({ type: "code", text: code.join("\n") });
      continue;
    }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    const item = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(line);
    if (heading) {
      flush();
      blocks.push({ type: "heading", level: heading[1]!.length, text: heading[2]! });
    } else if (item) {
      flush();
      // A numbered list counts on from its first number (`1.` `1.` `1.` reads 1, 2, 3), per indent
      // level: a nested list or a bullet between items does not break its parent's count. A bullet
      // of any kind shows as one.
      const indent = item[1]!.length;
      const numbered = /^(\d+)([.)])$/.exec(item[2]!);
      let previous: string | undefined;
      for (let j = blocks.length - 1; j >= 0; j--) {
        const b = blocks[j]!;
        if (b.type !== "item" || b.indent < indent) break;
        if (b.indent === indent) {
          previous = b.marker;
          break;
        }
      }
      const marker = !numbered ? "•" : previous && /^\d/.test(previous) ? `${parseInt(previous, 10) + 1}${numbered[2]}` : item[2]!;
      blocks.push({ type: "item", marker, indent, text: item[3]! });
    } else if (line.trim() === "") flush();
    else para.push(line);
  }
  flush();
  return blocks;
}

/** `**bold**`, `*italic*` / `_italic_` and `` `code` `` spans; the rest is plain. */
export function parseInline(text: string): { text: string; style?: "bold" | "italic" | "code" }[] {
  const spans: { text: string; style?: "bold" | "italic" | "code" }[] = [];
  const pattern = /`([^`]+)`|\*\*([^*]+)\*\*|\*([^*\s][^*]*)\*|\b_([^_]+)_\b/g;
  let at = 0;
  for (let m = pattern.exec(text); m; m = pattern.exec(text)) {
    if (m.index > at) spans.push({ text: text.slice(at, m.index) });
    if (m[1] !== undefined) spans.push({ text: m[1], style: "code" });
    else if (m[2] !== undefined) spans.push({ text: m[2], style: "bold" });
    else spans.push({ text: (m[3] ?? m[4])!, style: "italic" });
    at = m.index + m[0].length;
  }
  if (at < text.length) spans.push({ text: text.slice(at) });
  return spans;
}

function Inline({ text }: { text: string }) {
  const theme = useTheme();
  return (
    <>
      {parseInline(text).map((s, i) =>
        s.style === undefined ? (
          s.text
        ) : (
          <Text
            key={i}
            style={
              s.style === "bold"
                ? { fontWeight: "bold" }
                : s.style === "italic"
                  ? { fontStyle: "italic" }
                  : { fontFamily: MONO, backgroundColor: theme.colors.surfaceVariant }
            }
          >
            {s.text}
          </Text>
        ),
      )}
    </>
  );
}

export function LegacyMarkdown({ source }: { source: string }) {
  const theme = useTheme();
  return (
    <View style={{ gap: spacing.xs }}>
      {parseBlocks(source).map((b, i) => {
        switch (b.type) {
          case "heading":
            return (
              <Text key={i} variant={b.level <= 2 ? "titleMedium" : "titleSmall"} accessibilityRole="header" selectable>
                {b.text}
              </Text>
            );
          case "code":
            return (
              <Text
                key={i}
                testID="md-code-block"
                selectable
                style={{ fontFamily: MONO, backgroundColor: theme.colors.surfaceVariant, padding: spacing.sm, borderRadius: 4 }}
              >
                {b.text}
              </Text>
            );
          case "item":
            return (
              <Text key={i} testID="md-list-item" variant="bodyMedium" selectable>
                {`${b.marker} `}
                <Inline text={b.text} />
              </Text>
            );
          case "paragraph":
            return (
              <Text key={i} variant="bodyMedium" selectable>
                <Inline text={b.text} />
              </Text>
            );
        }
      })}
    </View>
  );
}
