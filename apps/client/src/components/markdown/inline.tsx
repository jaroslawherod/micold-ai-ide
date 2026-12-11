// Inline markdown tokens as nested, selectable Paper `Text` (#2377 FR-001 to FR-004, FR-011). Raw
// HTML and any token this file does not know show as their source text; nothing builds an element
// from agent text.
import React from "react";
import type { Token, Tokens } from "marked";
import { Text, type MD3Theme } from "react-native-paper";
import type { Translator } from "../../i18n/translator";
import { monoFamily } from "../../platform/fonts";
import { openExternalLink } from "../../platform/openLink";
import { safeLinkTarget } from "./linkPolicy";

export interface InlineContext {
  theme: MD3Theme;
  t: Translator["t"];
}

const NAMED: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " " };

/** Resolves the character references `marked` leaves in text (`&amp;`, `&#39;`, `&#x27;`). */
export function decodeEntities(text: string): string {
  return text.replace(/&(#x[0-9a-f]{1,6}|#[0-9]{1,7}|[a-z]+);/gi, (whole, ref: string) => {
    if (ref[0] !== "#") return NAMED[ref.toLowerCase()] ?? whole;
    const code = ref[1] === "x" || ref[1] === "X" ? parseInt(ref.slice(2), 16) : parseInt(ref.slice(1), 10);
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole;
  });
}

/** The children of a run of inline tokens, flat: a `text` token's own tokens join the run. */
export function inlineNodes(tokens: Token[] | undefined, ctx: InlineContext, prefix = ""): React.ReactNode[] {
  return (tokens ?? []).flatMap((token, i) => inlineNode(token, ctx, `${prefix}${i}`));
}

function span(key: string, style: object, children: React.ReactNode) {
  return (
    <Text key={key} selectable style={style}>
      {children}
    </Text>
  );
}

/** A safe link: no `href`, opened only by `openExternalLink` (FR-005). */
function linkText(key: string, target: string, ctx: InlineContext, children: React.ReactNode, label?: string) {
  return (
    <Text key={key} testID="md-link" accessibilityRole="link" accessibilityLabel={label} selectable style={{ color: ctx.theme.colors.primary, textDecorationLine: "underline" }} onPress={() => openExternalLink(target)}>
      {children}
    </Text>
  );
}

function inlineNode(token: Token, ctx: InlineContext, key: string): React.ReactNode | React.ReactNode[] {
  const { theme } = ctx;
  switch (token.type) {
    case "strong":
      return span(key, { fontWeight: "bold" }, inlineNodes((token as Tokens.Strong).tokens, ctx, `${key}.`));
    case "em":
      return span(key, { fontStyle: "italic" }, inlineNodes((token as Tokens.Em).tokens, ctx, `${key}.`));
    case "del":
      return span(key, { textDecorationLine: "line-through" }, inlineNodes((token as Tokens.Del).tokens, ctx, `${key}.`));
    case "codespan":
      return span(key, { fontFamily: monoFamily, backgroundColor: theme.colors.surfaceVariant }, (token as Tokens.Codespan).text);
    case "br":
      return "\n";
    case "text": {
      const text = token as Tokens.Text;
      return text.tokens?.length ? inlineNodes(text.tokens, ctx, `${key}.`) : decodeEntities(text.text);
    }
    case "escape":
      return (token as Tokens.Escape).text;
    case "checkbox":
      return null;
    case "link": {
      const link = token as Tokens.Link;
      const label = inlineNodes(link.tokens, ctx, `${key}.`);
      const target = safeLinkTarget(link.href);
      return target === null ? label : linkText(key, target, ctx, label);
    }
    case "image": {
      // Never an `Image`: loading it would send a request (FR-006, Principle IV). The alt text,
      // then the source as a link when it is http or https.
      const image = token as Tokens.Image;
      const alt = decodeEntities(image.text);
      const target = safeLinkTarget(image.href);
      const shown = alt || ctx.t("markdown.image");
      if (target === null || !/^https?:/i.test(target)) return shown;
      return [`${shown} `, linkText(key, target, ctx, target, ctx.t("markdown.imageLink", { alt: shown }))];
    }
    default:
      // `html` and anything unknown: the source as written.
      return token.raw;
  }
}
