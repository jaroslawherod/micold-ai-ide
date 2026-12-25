// Inline markdown tokens as nested, selectable Paper `Text` (#2377 FR-001 to FR-004, FR-011). Raw
// HTML and any token this file does not know show as their source text; nothing builds an element
// from agent text.
import React from "react";
import type { Token, Tokens } from "marked";
import { Text, type MD3Theme } from "react-native-paper";
import type { Translator } from "../../../../i18n/translator";
import { monoFamily } from "../../../../platform/fonts";
import { openExternalLink } from "../../../../platform/openLink";
import { safeLinkTarget } from "../../../../platform/linkPolicy";

export interface InlineContext {
  theme: MD3Theme;
  t: Translator["t"];
  /** Inside a link's label: an image there shows as its alt text only, never a second link. */
  inLink?: boolean;
}

// The named references agent text uses; any other stays as written.
const NAMED: Record<string, string> = {
  amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0", mdash: "\u2014", ndash: "\u2013", hellip: "\u2026",
  copy: "\u00a9", reg: "\u00ae", trade: "\u2122", deg: "\u00b0", times: "\u00d7", middot: "\u00b7", bull: "\u2022",
  larr: "\u2190", rarr: "\u2192", uarr: "\u2191", darr: "\u2193", harr: "\u2194", laquo: "\u00ab", raquo: "\u00bb",
  lsquo: "\u2018", rsquo: "\u2019", ldquo: "\u201c", rdquo: "\u201d", check: "\u2713",
};

/** Resolves the character references `marked` leaves in text (`&amp;`, `&#39;`, `&#x27;`). */
export function decodeEntities(text: string): string {
  return text.replace(/&(#x[0-9a-f]{1,6}|#[0-9]{1,7}|[a-z]+);/gi, (whole, ref: string) => {
    if (ref[0] !== "#") return NAMED[ref.toLowerCase()] ?? whole;
    const code = ref[1] === "x" || ref[1] === "X" ? parseInt(ref.slice(2), 16) : parseInt(ref.slice(1), 10);
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole;
  });
}

/** The text a run of inline tokens shows, without markup (an image's alt, a cell's width). */
export function plainText(tokens: Token[] | undefined): string {
  return (tokens ?? [])
    .map((token) => {
      const nested = (token as { tokens?: Token[] }).tokens;
      if (nested?.length) return plainText(nested);
      if (token.type === "br") return " ";
      if (token.type === "checkbox") return "";
      const text = (token as { text?: string }).text;
      return text === undefined ? token.raw : token.type === "text" ? decodeEntities(text) : text;
    })
    .join("");
}

/** The children of a run of inline tokens, flat: a `text` token's own tokens join the run. */
export function inlineNodes(tokens: Token[] | undefined, ctx: InlineContext, prefix = ""): React.ReactNode[] {
  return (tokens ?? []).flatMap((token, i, all) =>
    isPartialDestination(token, all[i - 1]) ? token.raw : inlineNode(token, ctx, `${prefix}${i}`),
  );
}

/**
 * A bare-URL autolink right after `](` (or `](<`) is the destination of a link still being typed
 * (research R1, US3 scenario 4): it shows as written, not as a live link to a truncated URL.
 */
function isPartialDestination(token: Token, before: Token | undefined): boolean {
  return token.type === "link" && !/^[[<]/.test(token.raw) && before?.type === "text" && /\]\(<?$/.test(before.raw);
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
  const open = () => openExternalLink(target);
  // A focused link opens on Enter too: react-native-web makes it focusable, but a span with no
  // `href` gets no click from the keyboard.
  const onKeyDown = (e: { key: string; preventDefault: () => void }) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    open();
  };
  return (
    <Text key={key} testID="md-link" accessibilityRole="link" accessibilityLabel={label} selectable style={{ color: ctx.theme.colors.primary, textDecorationLine: "underline" }} onPress={open} {...{ onKeyDown }}>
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
      const label = inlineNodes(link.tokens, { ...ctx, inLink: true }, `${key}.`);
      // `marked` leaves character references in a destination; decode before the policy checks it.
      const target = safeLinkTarget(decodeEntities(link.href));
      return target === null ? label : linkText(key, target, ctx, label);
    }
    case "image": {
      // Never an `Image`: loading it would send a request (FR-006, Principle IV). The alt text,
      // then the source as a link when it is http or https.
      const image = token as Tokens.Image;
      const shown = plainText(image.tokens) || ctx.t("markdown.image");
      const target = safeLinkTarget(decodeEntities(image.href));
      if (ctx.inLink || target === null || !/^https?:/i.test(target)) return shown;
      return [`${shown} `, linkText(key, target, ctx, target, ctx.t("markdown.imageLink", { alt: shown }))];
    }
    default:
      // `html` and anything unknown: the source as written.
      return token.raw;
  }
}
