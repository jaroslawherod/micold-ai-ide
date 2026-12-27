// 2377 T026 (FR-013, research R2 and R3): only a closed fence in a registered language under the size
// cap is highlighted, and the highlighter returns a hast tree, never HTML.
import { HIGHLIGHT_MAX_CHARS, highlight, highlightable } from "../../../../../src/features/sessions/transcript/markdown/highlight";
import { isFenceClosed } from "../../../../../src/features/sessions/transcript/markdown/lex";

type HastNode = { type: string; properties?: { className?: string[] }; children?: HastNode[] };
const classes = (node: HastNode): string[] => [...(node.properties?.className ?? []), ...(node.children ?? []).flatMap(classes)];

describe("isFenceClosed", () => {
  it.each([
    ["a backtick fence closed by its opener", "```ts\nx\n```"],
    ["a closer longer than the opener", "```\nx\n`````"],
    ["a tilde fence closed by tildes", "~~~\nx\n~~~"],
    ["a closer followed by blank lines", "```\nx\n```\n\n"],
    ["indented code", "    code line\n    more"],
    ["a closer followed by fence characters, as marked reads it", "```ts\nx\n```~"],
  ])("is true for %s", (_, raw) => expect(isFenceClosed(raw)).toBe(true));

  it.each([
    ["an open fence", "```ts\nx\n"],
    ["an open fence with no body", "```ts"],
    ["a closer shorter than the opener", "````\nx\n```"],
    ["a closer of the other character", "```\nx\n~~~"],
    ["a closer with an info string", "```\nx\n```ts"],
    ["a closer followed by a tab, which marked does not read as a closer", "```\nx\n```\t"],
  ])("is false for %s", (_, raw) => expect(isFenceClosed(raw)).toBe(false));
});

describe("highlightable", () => {
  it("caps a block at 20,000 characters", () => {
    expect(HIGHLIGHT_MAX_CHARS).toBe(20_000);
    expect(highlightable("ts", "x".repeat(20_000), true)).toBe(true);
    expect(highlightable("ts", "x".repeat(20_001), true)).toBe(false);
  });

  it("needs a closed fence", () => {
    expect(highlightable("ts", "const a = 1", false)).toBe(false);
    expect(highlightable("ts", "const a = 1", true)).toBe(true);
  });

  it.each(["bash", "typescript", "javascript", "json", "rust", "python", "yaml", "ini", "diff", "go", "xml", "css", "sql", "markdown"])(
    "registers the language %s",
    (lang) => expect(highlightable(lang, "x", true)).toBe(true),
  );

  it.each(["sh", "shell", "zsh", "ts", "tsx", "js", "jsx", "rs", "py", "yml", "toml", "patch", "html", "svg", "md"])(
    "registers the alias %s",
    (alias) => expect(highlightable(alias, "x", true)).toBe(true),
  );

  it("does not register an unknown or missing language", () => {
    expect(highlightable("cobol", "x", true)).toBe(false);
    expect(highlightable(undefined, "x", true)).toBe(false);
  });
});

describe("highlight", () => {
  it("returns a hast root whose elements carry highlight.js classes", () => {
    const root = highlight("ts", "const a = 1") as unknown as HastNode;
    expect(root.type).toBe("root");
    expect(classes(root)).toContain("hljs-keyword");
  });
});
