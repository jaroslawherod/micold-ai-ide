// 2377 T005 (FR-001, FR-002, FR-007, research R1 and R4): lexing never throws, GFM is on, and the
// block and reference keys are stable across streaming chunks.
import { Lexer, type Token, type Tokens } from "marked";
import { blockKey, lexSafely, refsKey } from "../../src/components/markdown/lex";

const nonSpace = (tokens: Token[]) => tokens.filter((t) => t.type !== "space");

describe("lexSafely", () => {
  afterEach(() => jest.restoreAllMocks());

  it("gives no block for empty or whitespace-only text", () => {
    expect(nonSpace(lexSafely(""))).toEqual([]);
    expect(nonSpace(lexSafely("  \n\n \t\n"))).toEqual([]);
  });

  it("lexes GFM tables, task lists and strikethrough", () => {
    const [table] = nonSpace(lexSafely("| a | b |\n|---|---|\n| 1 | 2 |"));
    expect(table!.type).toBe("table");

    const [list] = nonSpace(lexSafely("- [x] done\n- [ ] open"));
    expect(list!.type).toBe("list");
    const items = (list as Tokens.List).items;
    expect(items.map((i) => [i.task, i.checked])).toEqual([
      [true, true],
      [true, false],
    ]);

    const [para] = nonSpace(lexSafely("a ~~x~~ b"));
    expect((para as Tokens.Paragraph).tokens.map((t) => t.type)).toContain("del");
  });

  it("falls back to one paragraph of the source when the lexer throws", () => {
    jest.spyOn(Lexer, "lex").mockImplementation(() => {
      throw new Error("boom");
    });
    const source = "# not\n\n| a |";
    const tokens = lexSafely(source);
    expect(tokens).toHaveLength(1);
    expect(tokens[0]).toMatchObject({ type: "paragraph", raw: source, text: source });
  });
});

describe("blockKey", () => {
  it("ignores trailing newlines of the raw source", () => {
    const a = { type: "paragraph", raw: "para\n" } as Token;
    const b = { type: "paragraph", raw: "para\n\n" } as Token;
    expect(blockKey(a)).toBe(blockKey(b));
  });

  it("differs between token types with the same raw source", () => {
    const para = { type: "paragraph", raw: "x" } as Token;
    const heading = { type: "heading", raw: "x" } as Token;
    expect(blockKey(para)).not.toBe(blockKey(heading));
  });
});

describe("refsKey", () => {
  it("is empty with no reference definitions", () => {
    expect(refsKey({})).toBe("");
    expect(refsKey(lexSafely("plain text").links)).toBe("");
  });

  it("lists the sorted label=href pairs", () => {
    const key = refsKey({ zed: { href: "https://z", title: null }, alpha: { href: "https://a", title: null } });
    expect(key).toBe("alpha=https://a\nzed=https://z");
    expect(refsKey(lexSafely("[b]: https://b\n[a]: https://a\n").links)).toBe("a=https://a\nb=https://b");
  });
});
