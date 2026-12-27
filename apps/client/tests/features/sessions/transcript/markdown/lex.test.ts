// 2377 T005, T035 (FR-001, FR-002, FR-007, FR-008, research R1 and R4): lexing never throws, GFM is
// on, a streaming tail that may be a partial fence is held back, and the block and reference keys are
// stable across streaming chunks.
import { Lexer, type Token, type Tokens } from "marked";
import { blockKey, lexSafely, refsKey, trimStreamingTail } from "../../../../../src/features/sessions/transcript/markdown/lex";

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

describe("trimStreamingTail", () => {
  it.each(["`", "``", "~", "~~", "   ``", "  ~"])("drops a last line of %j outside a fence: it may open one", (tail) => {
    expect(trimStreamingTail(`para\n\n${tail}`)).toBe("para\n\n");
    expect(trimStreamingTail(tail)).toBe("");
  });

  it.each(["```", "~~~", "x``", "    ``", "`` x", "a `"])("keeps a last line of %j outside a fence", (tail) => {
    expect(trimStreamingTail(`para\n\n${tail}`)).toBe(`para\n\n${tail}`);
  });

  it("inside an open fence, drops a last line of the fence character shorter than the opener", () => {
    expect(trimStreamingTail("````ts\nconst a = 1\n``")).toBe("````ts\nconst a = 1\n");
    expect(trimStreamingTail("````ts\nconst a = 1\n```")).toBe("````ts\nconst a = 1\n");
    expect(trimStreamingTail("~~~\nx\n~~")).toBe("~~~\nx\n");
  });

  it("inside an open fence, keeps a closer as long as the opener, other characters, and code", () => {
    for (const source of ["````ts\nconst a = 1\n````", "```\nx\n~~", "```\nx\n`` y", "```\nx\n    `", "```ts\nconst a"]) {
      expect(trimStreamingTail(source)).toBe(source);
    }
  });

  it("drops the start of an opener again once the earlier fence is closed", () => {
    expect(trimStreamingTail("```\nx\n```\n\n``")).toBe("```\nx\n```\n\n");
  });

  it("keeps every line that ends in a newline, and any other source", () => {
    for (const source of ["``\n", "```\nx\n``\n", "", "hello", "**x", "[text](http://ex", "| a | b |"]) {
      expect(trimStreamingTail(source)).toBe(source);
    }
  });
});

describe("streaming prefixes", () => {
  const DOC = [
    "# Title",
    "",
    "Some **bold** and *em* text with a [link](https://e.x/a) and a [ref].",
    "",
    "- one",
    "  - nested",
    "- two",
    "",
    "| a | b |",
    "|---|---|",
    "| 1 | 2 |",
    "",
    "```ts",
    "const a = 1;",
    "```",
    "",
    "~~~",
    "tilde",
    "~~~",
    "",
    "Tail ~~del~~ and `code`.",
    "",
    "[ref]: https://e.x/r",
    "",
  ].join("\n");
  const keysOf = (source: string) => nonSpace(lexSafely(trimStreamingTail(source))).map(blockKey);

  it("lexes every prefix of a mixed document without throwing", () => {
    for (let n = 0; n <= DOC.length; n++) expect(() => keysOf(DOC.slice(0, n))).not.toThrow();
  });

  it("keeps every block but the last at the same index with the same key as text is appended", () => {
    const keys = Array.from({ length: DOC.length + 1 }, (_, n) => keysOf(DOC.slice(0, n)));
    const broken: string[] = [];
    for (let a = 0; a < keys.length; a++) {
      for (let b = a + 1; b < keys.length; b++) {
        for (let i = 0; i < keys[a]!.length - 1; i++) {
          if (keys[b]![i] !== keys[a]![i]) broken.push(`prefix ${a} block ${i} changed by prefix ${b}`);
        }
      }
    }
    expect(broken.slice(0, 5)).toEqual([]);
  });
});
