// Whether the caret of a multi-line field is on its first or last line as displayed (2376 FR-005,
// research.md R3). A browser tells neither, so the field's text is laid out again in a hidden copy and the
// tops of characters are compared. Where a line wraps one caret position is on two lines, and no browser
// says which: it then counts as on neither edge, so the browser moves the caret first. Without a DOM or a
// layout (native, jsdom) only line breaks count.

/** A field's text and selection; `field` is what a line is measured with. */
export interface FieldCaret {
  text: string;
  start: number;
  end: number;
  field: HTMLTextAreaElement | null;
}

/** The text and selection of a key event's target, read from the page: state can be one event old. */
export function fieldCaret(target: unknown): FieldCaret | null {
  if (typeof HTMLTextAreaElement === "undefined" || !(target instanceof HTMLTextAreaElement)) return null;
  return { text: target.value, start: target.selectionStart, end: target.selectionEnd, field: target };
}

export function onFirstLine({ text, start, field }: FieldCaret): boolean {
  if (start === 0) return true;
  if (text.lastIndexOf("\n", start - 1) !== -1) return false;
  // The character after the caret, so a wrap counts as the lower line. A line break ends the line it is on.
  const after = text[start] === "\n" ? start - 1 : start;
  return onOneLine(field, text, 0, after);
}

export function onLastLine({ text, start, field }: FieldCaret): boolean {
  if (start === text.length) return true;
  if (text.indexOf("\n", start) !== -1) return false;
  // The character before the caret, so a wrap counts as the upper line.
  const before = start === 0 || text[start - 1] === "\n" ? start : start - 1;
  return onOneLine(field, text, before, text.length);
}

/** What decides where the text wraps, beside the width. */
const COPIED = [
  "direction",
  "font-family",
  "font-feature-settings",
  "font-kerning",
  "font-size",
  "font-stretch",
  "font-style",
  "font-variant",
  "font-weight",
  "letter-spacing",
  "line-break",
  "line-height",
  "overflow-wrap",
  "padding-bottom",
  "padding-left",
  "padding-right",
  "padding-top",
  "tab-size",
  "text-indent",
  "text-transform",
  "word-break",
  "word-spacing",
];

/** Whether characters `a` and `b` of `text` are on one displayed line of `field`; the character at the
 * text's length stands for its end. True when there is no layout to tell. */
function onOneLine(field: HTMLTextAreaElement | null, text: string, a: number, b: number): boolean {
  if (!field) return true;
  const styles = getComputedStyle(field);
  const copy = document.createElement("div");
  for (const name of COPIED) copy.style.setProperty(name, styles.getPropertyValue(name));
  copy.style.position = "absolute";
  copy.style.top = "0";
  copy.style.left = "0";
  copy.style.visibility = "hidden";
  copy.style.whiteSpace = "pre-wrap";
  copy.style.boxSizing = "border-box";
  copy.style.width = `${innerWidth(field, styles)}px`;
  // The zero-width space gives the end of the text a line of its own to be measured on.
  const node = document.createTextNode(`${text}\u200b`);
  copy.append(node);
  document.body.append(copy);
  try {
    if (copy.getBoundingClientRect().height === 0) return true;
    const first = characterBox(node, a);
    const second = characterBox(node, b);
    if (!first || !second) return false;
    return Math.abs(first.top - second.top) < Math.min(first.height, second.height) / 2;
  } finally {
    copy.remove();
  }
}

/** The width inside the borders and beside the scrollbar. `clientWidth` alone is rounded, and half a pixel
 * can move a word to the next line. */
function innerWidth(field: HTMLTextAreaElement, styles: CSSStyleDeclaration): number {
  const borders = parseFloat(styles.borderLeftWidth) + parseFloat(styles.borderRightWidth) || 0;
  const beside = field.offsetWidth - field.clientWidth - borders;
  // Less than two pixels is rounding, not a scrollbar.
  return field.getBoundingClientRect().width - borders - (beside < 2 ? 0 : beside);
}

/** The box of the character at `i`; both halves of a surrogate pair have that of the pair. */
function characterBox(node: Text, i: number): DOMRect | undefined {
  const inPair = (at: number) => /^[\ud800-\udbff][\udc00-\udfff]$/.test(node.data.slice(at, at + 2));
  const start = i > 0 && inPair(i - 1) ? i - 1 : i;
  const range = document.createRange();
  range.setStart(node, start);
  range.setEnd(node, start + (inPair(start) ? 2 : 1));
  const boxes = range.getClientRects();
  return boxes[boxes.length - 1];
}
