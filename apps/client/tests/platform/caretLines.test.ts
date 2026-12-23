// 2376 T003 (FR-005, research.md R3): whether the caret is on the first or last line. jsdom lays nothing
// out, so only line breaks count here, as on native; wrapped lines are held by composer-history.spec.ts.
import { fieldCaret, onFirstLine, onLastLine, type FieldCaret } from "../../src/platform/caretLines";

const field = (text: string, start: number, end = start) => {
  const el = document.createElement("textarea");
  el.value = text;
  document.body.appendChild(el);
  el.setSelectionRange(start, end);
  return el;
};
const withoutDom = (text: string, at: number): FieldCaret => ({ text, start: at, end: at, field: null });
const inJsdom = (text: string, at: number) => fieldCaret(field(text, at))!;

describe.each([
  ["with no DOM", withoutDom],
  ["with no layout", inJsdom],
])("%s", (_name, caret) => {
  // text, caret, on the first line, on the last line
  it.each<[string, number, boolean, boolean]>([
    ["", 0, true, true],
    ["one line", 0, true, true],
    ["one line", 3, true, true],
    ["one line", 8, true, true],
    ["a\nb\nc", 0, true, false],
    ["a\nb\nc", 1, true, false],
    ["a\nb\nc", 2, false, false],
    ["a\nb\nc", 3, false, false],
    ["a\nb\nc", 4, false, true],
    ["a\nb\nc", 5, false, true],
    ["a\n", 2, false, true],
    ["\n", 0, true, false],
  ])("%j with the caret at %d", (text, at, first, last) => {
    expect(onFirstLine(caret(text, at))).toBe(first);
    expect(onLastLine(caret(text, at))).toBe(last);
    // Nothing of a measurement is left behind.
    expect(document.querySelectorAll("body > div")).toHaveLength(0);
  });
});

describe("the field of a key press", () => {
  afterEach(() => document.body.replaceChildren());

  it("is read for its text and selection", () => {
    const el = field("abc", 1, 2);
    expect(fieldCaret(el)).toEqual({ text: "abc", start: 1, end: 2, field: el });
  });

  it("is nothing when the target is not a text field", () => {
    expect(fieldCaret(document.createElement("div"))).toBeNull();
    expect(fieldCaret(undefined)).toBeNull();
    expect(fieldCaret(7)).toBeNull();
  });
});
