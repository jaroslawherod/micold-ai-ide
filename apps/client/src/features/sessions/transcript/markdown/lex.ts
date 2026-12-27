// Lexing for the markdown renderer (#2377, research R1 and R4). `marked` is used as a lexer only:
// its HTML renderer is never called, so no HTML string is ever built from agent text.
import { Lexer, type Links, type Token, type TokensList } from "marked";

/** GFM tokens of `source`; never throws: on any lexer error, one paragraph of the source as written. */
export function lexSafely(source: string): TokensList {
  try {
    return Lexer.lex(source, { gfm: true });
  } catch {
    const fallback: Token = { type: "paragraph", raw: source, text: source, tokens: [{ type: "text", raw: source, text: source }] };
    return Object.assign([fallback], { links: {} });
  }
}

/** A block's identity across streaming chunks: its type and source, trailing newlines dropped. */
export function blockKey(token: Token): string {
  return `${token.type}:${token.raw.replace(/\n+$/, "")}`;
}

/** The reference definitions of a message as sorted `label=href` lines; `""` when there are none. */
export function refsKey(links: Links): string {
  return Object.keys(links)
    .sort()
    .map((label) => `${label}=${links[label]!.href}`)
    .join("\n");
}

const FENCE = /^ {0,3}(`{3,}|~{3,})/;
/** A closing fence as marked reads one: the fence, then only backticks, tildes and spaces. */
const CLOSER = /^ {0,3}(`{3,}|~{3,})[~`]* *$/;
/** A line of only backticks or only tildes, up to 3 spaces in: a fence, or the start of one. */
const FENCE_CHARS = /^ {0,3}(`+|~+)$/;

/** The opener of the fence still open at the end of `text` (whole lines), or null. */
function openFence(text: string): string | null {
  let open: string | null = null;
  for (const line of text.split("\n")) {
    if (open === null) {
      const opener = FENCE.exec(line);
      // A backtick fence's info string has no backtick (CommonMark 4.5).
      if (opener && !(opener[1]![0] === "`" && line.slice(opener[0].length).includes("`"))) open = opener[1]!;
    } else {
      const closer = CLOSER.exec(line)?.[1];
      if (closer && closer[0] === open[0] && closer.length >= open.length) open = null;
    }
  }
  return open;
}

/**
 * The source to lex while a message streams (research R1, *Streaming tail rule*): an unterminated
 * last line that may still become a fence is held back, so it never flashes as a literal paragraph
 * or as code. Outside a fence that is 1 or 2 backticks or tildes; inside one, the fence's character
 * fewer times than its opener. Every other source is returned unchanged.
 */
export function trimStreamingTail(source: string): string {
  const start = source.lastIndexOf("\n") + 1;
  const run = FENCE_CHARS.exec(source.slice(start))?.[1];
  if (!run) return source;
  const open = openFence(source.slice(0, start));
  const partial = open === null ? run.length < 3 : run[0] === open[0] && run.length < open.length;
  return partial ? source.slice(0, start) : source;
}

/**
 * A code block's closing fence has arrived (research R3): its last non-blank line is a fence of the
 * opener's character, at least as long, with no info string. Indented code is always closed.
 */
export function isFenceClosed(raw: string): boolean {
  const lines = raw.split("\n");
  while (lines.length > 1 && lines[lines.length - 1]!.trim() === "") lines.pop();
  const opener = FENCE.exec(lines[0] ?? "")?.[1];
  if (!opener) return true;
  if (lines.length < 2) return false;
  const closer = CLOSER.exec(lines[lines.length - 1]!)?.[1];
  return !!closer && closer[0] === opener[0] && closer.length >= opener.length;
}
