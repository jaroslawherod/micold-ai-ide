// 2377 T010-T011 (FR-001 to FR-003, FR-011, SC-001, US1 scenarios 1-4): the shared renderer shows
// CommonMark and GFM as themed, selectable text, never throws, and keeps wide content scrollable.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { Markdown } from "../../../../../src/features/sessions/transcript/markdown";
import * as clipboard from "../../../../../src/platform/clipboard";
import { monoFamily } from "../../../../../src/platform/fonts";
import { buildTheme } from "../../../../../src/theme/buildTheme";
import { renderWithApi } from "../../../../support/renderWithApi";

const theme = buildTheme("light");
const show = async (source: string) => {
  await renderWithApi(<Markdown source={source} />).view;
};
type Node = { type: string; props: Record<string, unknown> & { style?: unknown }; children: (Node | string)[]; parent: Node | null };
const styleOf = (el: { props: { style?: unknown } }) => StyleSheet.flatten(el.props.style as never) ?? {};
/** Host `Text` nodes of the render, in tree order. */
const texts = (): Node[] => {
  const found: Node[] = [];
  const walk = (n: Node) => {
    if (n.type === "Text") found.push(n);
    for (const c of n.children) if (typeof c !== "string") walk(c);
  };
  if (screen.root) walk(screen.root as unknown as Node);
  return found;
};
/** All visible text: each Text's own strings (a nested Text counted once, on its own). */
const allText = () =>
  texts()
    .flatMap((t) => t.children.filter((c): c is string => typeof c === "string"))
    .join("");
const insideHorizontalScroll = (el: unknown) => {
  for (let p = (el as Node).parent; p; p = p.parent) if (p.type === "RCTScrollView" && p.props.horizontal) return true;
  return false;
};

describe("Markdown elements", () => {
  it("renders a GFM table with a header row and body rows, cells in order", async () => {
    await show("| h1 | h2 |\n|---|:-:|\n| a | b |\n| c | d |");
    const table = screen.getByTestId("md-table");
    const rows = screen.getAllByTestId("md-table-row");
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveTextContent("h1h2");
    expect(rows[1]).toHaveTextContent("ab");
    expect(rows[2]).toHaveTextContent("cd");
    expect(table).toHaveTextContent("h1h2abcd");
  });

  it("renders a blockquote", async () => {
    await show("> quoted words");
    expect(screen.getByTestId("md-blockquote")).toHaveTextContent("quoted words");
  });

  it("renders task list items with their checked state", async () => {
    await show("- [x] done\n- [ ] todo");
    const boxes = screen.getAllByRole("checkbox");
    expect(boxes.map((b) => b.props.accessibilityState?.checked)).toEqual([true, false]);
    expect(allText()).not.toMatch(/\[x\]|\[ \]/);
  });

  it("indents a nested list under its parent item", async () => {
    await show("- outer\n  - inner");
    const items = screen.getAllByTestId("md-list-item");
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveTextContent("• outer");
    expect(items[1]).toHaveTextContent("• inner");
    const nested = screen.getByTestId("md-list-nested");
    expect(styleOf(nested).paddingStart).toBeGreaterThan(0);
    expect(nested).toHaveTextContent("• inner");
  });

  it("strikes through ~~struck~~ text", async () => {
    await show("a ~~struck~~ word");
    expect(styleOf(screen.getByText("struck")).textDecorationLine).toBe("line-through");
  });

  it("draws a horizontal rule", async () => {
    await show("above\n\n---\n\nbelow");
    expect(styleOf(screen.getByTestId("md-hr")).backgroundColor).toBe(theme.colors.outlineVariant);
  });

  it("keeps hard line breaks of both forms", async () => {
    await show("one  \ntwo\\\nthree");
    expect(allText()).toContain("one\ntwo\nthree");
  });

  it("numbers an ordered list from its start", async () => {
    await show("3. a\n4. b");
    const items = screen.getAllByTestId("md-list-item");
    expect(items[0]).toHaveTextContent("3. a");
    expect(items[1]).toHaveTextContent("4. b");
  });

  it("renders headings of levels 1 to 6", async () => {
    await show([1, 2, 3, 4, 5, 6].map((n) => `${"#".repeat(n)} H${n}`).join("\n"));
    for (const n of [1, 2, 3, 4, 5, 6]) expect(screen.getByRole("header", { name: `H${n}` })).toBeTruthy();
  });

  it("renders emphasis, strong and inline code", async () => {
    await show("*em* **strong** `code`");
    expect(styleOf(screen.getByText("em")).fontStyle).toBe("italic");
    expect(styleOf(screen.getByText("strong")).fontWeight).toBe("bold");
    expect(styleOf(screen.getByText("code")).fontFamily).toBe(monoFamily);
  });

  it("shows fenced and indented code under md-code-block in the mono font", async () => {
    await show("```sh\nmise run gate\n```\n\nText\n\n    indented code");
    const blocks = screen.getAllByTestId("md-code-block");
    expect(blocks).toHaveLength(2);
    expect(blocks[0]).toHaveTextContent("mise run gate");
    expect(blocks[1]).toHaveTextContent("indented code");
    blocks.forEach((b) => expect(styleOf(b).fontFamily).toBe(monoFamily));
  });

  it("SC-001: leaves no raw markup of a table, link, quote, task list or nested list", async () => {
    await show("| a | b |\n|---|---|\n| 1 | 2 |\n\nSee [docs](https://e.x).\n\n> said\n\n- [ ] task\n- [x] done\n\n- top\n  - sub");
    const text = allText();
    for (const raw of ["|", "> ", "- [ ]", "[x]", "]("]) expect(text).not.toContain(raw);
    expect(screen.getByTestId("md-table")).toBeTruthy();
    expect(screen.getByTestId("md-blockquote")).toBeTruthy();
    expect(screen.getByTestId("md-link")).toBeTruthy();
  });
});

describe("Markdown edge cases", () => {
  it("renders nothing for empty and whitespace-only source", async () => {
    await show("");
    expect(texts()).toHaveLength(0);
    await screen.unmount();
    await show("  \n\n \t ");
    expect(texts()).toHaveLength(0);
  });

  it("shows a lone *, 1) mid-sentence and < in prose as written", async () => {
    await show("a * b, see 1) here, x < y");
    expect(allText()).toBe("a * b, see 1) here, x < y");
  });

  it("resolves common character references and leaves unknown ones as written", async () => {
    await show("Done &mdash; see &rarr; next &amp; &#39;q&#x27; &bogus;");
    expect(allText()).toBe("Done — see → next & 'q' &bogus;");
  });

  it("renders a 12-level nested list and quote without throwing", async () => {
    const list = Array.from({ length: 12 }, (_, i) => `${"  ".repeat(i)}- level ${i + 1}`).join("\n");
    await show(list);
    expect(screen.getAllByTestId("md-list-item")).toHaveLength(12);
    await screen.unmount();
    await show(`${"> ".repeat(12)}deep`);
    expect(screen.getAllByTestId("md-blockquote")).toHaveLength(12);
  });

  it("shows content past the 32-container cap as its plain raw text", async () => {
    await show(`${"> ".repeat(34)}deep`);
    expect(screen.getAllByTestId("md-blockquote")).toHaveLength(32);
    expect(screen.getByText(/^>\s*>\s*deep$/)).toBeTruthy();
  });

  it("keeps a wide table and a long code line inside a horizontal ScrollView", async () => {
    const wide = `| ${Array.from({ length: 30 }, (_, i) => `column ${i}`).join(" | ")} |\n|${"---|".repeat(30)}\n| ${"x | ".repeat(30)}`;
    await show(`${wide}\n\n\`\`\`\n${"y".repeat(500)}\n\`\`\``);
    expect(insideHorizontalScroll(screen.getByTestId("md-table"))).toBe(true);
    expect(insideHorizontalScroll(screen.getByTestId("md-code-block"))).toBe(true);
  });

  it("keeps two instances apart", async () => {
    await renderWithApi(
      <>
        <Markdown source="first **one**" testID="a" />
        <Markdown source="second *two*" testID="b" />
      </>,
    ).view;
    expect(screen.getByTestId("a")).toHaveTextContent("first one");
    expect(screen.getByTestId("b")).toHaveTextContent("second two");
  });

  it("shows copy feedback only in the instance whose copy was pressed", async () => {
    const copy = jest.spyOn(clipboard, "copyText").mockResolvedValue(true);
    await renderWithApi(
      <>
        <Markdown source={"```\none\n```"} testID="a" />
        <Markdown source={"```\ntwo\n```"} testID="b" />
      </>,
    ).view;
    await act(async () => fireEvent.press(within(screen.getByTestId("b")).getByTestId("md-code-copy")));
    expect(copy).toHaveBeenCalledWith("two");
    expect(within(screen.getByTestId("b")).getByTestId("md-code-feedback")).toHaveTextContent("Copied.");
    expect(within(screen.getByTestId("a")).queryByTestId("md-code-feedback")).toBeNull();
    copy.mockRestore();
  });
});

describe("Markdown theme and selection", () => {
  it("colors text, code, rules and the quote bar from the theme", async () => {
    await show("plain words\n\n> quote\n\n---\n\n```\ncode\n```");
    expect(styleOf(screen.getByText("plain words")).color).toBe(theme.colors.onSurface);
    const code = screen.getByTestId("md-code-block");
    // The block's surface is the scroller around it: it spans the row, not only the text (#2381 M5.3).
    expect(within(screen.getByTestId("md-code-surface")).getByTestId("md-code-block")).toBe(code);
    expect(styleOf(screen.getByTestId("md-code-surface")).backgroundColor).toBe(theme.colors.surfaceVariant);
    expect(styleOf(code).fontFamily).toBe(monoFamily);
    expect(styleOf(screen.getByTestId("md-blockquote")).borderStartColor).toBe(theme.colors.outlineVariant);
    expect(styleOf(screen.getByTestId("md-hr")).backgroundColor).toBe(theme.colors.outlineVariant);
  });

  it("makes every rendered Text selectable", async () => {
    await show("# H\n\npara *em* `c` ~~d~~\n\n- [x] t\n\n| a |\n|---|\n| b |\n\n> q\n\n```\nx\n```\n\n<b>raw</b>");
    const all = texts();
    expect(all.length).toBeGreaterThan(5);
    // The copy action's icon glyph is a control, not text (plan, *Selection*).
    const inCopyAction = (n: Node) => {
      for (let p: Node | null = n; p; p = p.parent) if (p.props.testID === "md-code-copy") return true;
      return false;
    };
    all.filter((t) => !inCopyAction(t)).forEach((t) => expect(t.props.selectable).toBe(true));
  });
});

// 3069 FR-201, SC-201: prose keeps a readable line; tables and code use the width they are given.
describe("Markdown widths", () => {
  const capped = (el: unknown) => {
    for (let n = el as Node | null; n; n = n.parent) if ((styleOf(n) as { maxWidth?: unknown }).maxWidth === 720) return true;
    return false;
  };

  it("keeps paragraphs, headings, lists and quotes at 720 px", async () => {
    await show("# Head\n\nwords\n\n- item\n\n> quoted");
    for (const text of ["Head", "words", "item", "quoted"]) expect([text, capped(screen.getByText(text))]).toEqual([text, true]);
  });

  it("does not cap a table or a code block, also one inside a list", async () => {
    await show("| h |\n|---|\n| a |\n\n```\ncode\n```\n\n- item\n\n  ```\n  inner\n  ```");
    expect(capped(screen.getByTestId("md-table"))).toBe(false);
    for (const code of screen.getAllByTestId("md-code-block")) expect(capped(code)).toBe(false);
    expect(capped(screen.getByText("item"))).toBe(true);
  });
});
