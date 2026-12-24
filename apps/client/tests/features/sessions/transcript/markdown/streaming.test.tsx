// 2377 T036 (FR-007, FR-008, SC-003, US3 scenarios 1-6, research R1 and R4): a message re-rendered with
// growing prefixes, one character at a time, never re-renders or remounts a block that is already
// complete, never shows a fence's characters, and shows partial links and emphasis as written.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { Markdown } from "../../../../../src/features/sessions/transcript/markdown";
import * as blocks from "../../../../../src/features/sessions/transcript/markdown/blocks";
import { lexSafely, trimStreamingTail } from "../../../../../src/features/sessions/transcript/markdown/lex";
import { renderWithApi } from "../../../../support/renderWithApi";

// Hundreds of re-renders per case.
jest.setTimeout(60_000);

type Node = { type: string; children: (Node | string)[] };
/** All visible text: each host Text's own strings, in tree order. */
const allText = () => {
  const out: string[] = [];
  const walk = (n: Node) => {
    if (n.type === "Text") out.push(...n.children.filter((c): c is string => typeof c === "string"));
    for (const c of n.children) if (typeof c !== "string") walk(c);
  };
  if (screen.root) walk(screen.root as unknown as Node);
  return out.join("");
};
const blockCount = (source: string) => lexSafely(trimStreamingTail(source)).filter((t) => t.type !== "space").length;

/** Renders `doc` one character at a time; `step` runs after each prefix is shown. */
async function stream(doc: string, step: (prefix: string, rendered: number[]) => void, from = 1) {
  const spy = jest.spyOn(blocks, "renderBlock");
  const { view, rerender } = renderWithApi(<Markdown source={doc.slice(0, from)} />);
  await view;
  for (let n = from + 1; n <= doc.length; n++) {
    spy.mockClear();
    await act(async () => rerender(<Markdown source={doc.slice(0, n)} />));
    // The top-level blocks rendered at this step, by index.
    step(
      doc.slice(0, n),
      spy.mock.calls.map((call) => Number(call[3])),
    );
  }
}

const DOC = [
  "# Plan",
  "",
  "First **bold** and *em* with a [link](https://e.x/a).",
  "",
  "- one",
  "  - nested",
  "- two",
  "",
  "| a | b |",
  "|---|---|",
  "| 1 | 2 |",
  "| 3 | 4 |",
  "",
  "```ts",
  "const a = 1;",
  "const b = 2;",
  "```",
  "",
  "~~~",
  "plain",
  "~~~",
  "",
  "> quoted",
  "",
  "Done.",
].join("\n");

describe("Markdown while a message streams", () => {
  afterEach(() => jest.restoreAllMocks());

  it("never re-renders a complete block and never shows a fence's characters (SC-003)", async () => {
    const touched: string[] = [];
    const fences: string[] = [];
    const remounted: string[] = [];
    // Block 0's host node once block 0 is complete: the same instance at every later step.
    let heading: ReturnType<typeof screen.getByText> | undefined;
    let before = 0;
    await stream(DOC, (prefix, rendered) => {
      // Blocks before the previous step's last one were complete: none of them may render again.
      for (const index of rendered) if (index < before - 1) touched.push(`block ${index} at length ${prefix.length}`);
      before = blockCount(prefix);
      if (prefix.length > "# Plan\n\n".length) {
        heading ??= screen.getByText("Plan");
        if (screen.getByText("Plan") !== heading) remounted.push(`block 0 at length ${prefix.length}`);
      }
      const shown = allText();
      if (/```|~~~/.test(shown)) fences.push(`length ${prefix.length}: ${JSON.stringify(shown.slice(-40))}`);
      for (const code of screen.queryAllByTestId("md-code-block")) {
        const text = (code.children as unknown[]).join("");
        if (/[`~]/.test(text)) fences.push(`length ${prefix.length}: code ${JSON.stringify(text)}`);
      }
    });
    expect(touched).toEqual([]);
    expect(remounted).toEqual([]);
    expect(fences).toEqual([]);
  });

  it("shows an open fence as a code block that grows (scenario 1)", async () => {
    const doc = "Intro\n\n```ts\nconst a = 1;\nconst b";
    const seen: string[] = [];
    await stream(
      doc,
      () => {
        const code = screen.queryByTestId("md-code-block");
        if (code) seen.push((code.children as unknown[]).join(""));
      },
      "Intro\n\n".length,
    );
    expect(seen[seen.length - 1]).toBe("const a = 1;\nconst b");
    // The code only ever grows.
    for (let i = 1; i < seen.length; i++) expect(seen[i]!.startsWith(seen[i - 1]!)).toBe(true);
  });

  it("keeps complete table rows while the last row arrives (scenario 2)", async () => {
    const head = "| h1 | h2 |\n|---|---|\n| a | b |\n";
    await stream(
      `${head}| c | d |`,
      () => {
        const rows = screen.getAllByTestId("md-table-row");
        expect(rows[0]).toHaveTextContent("h1h2");
        expect(rows[1]).toHaveTextContent("ab");
      },
      head.length,
    );
  });

  it.each(["[text](http://ex", "[text](https://e.x/pa", "[text](www.ex", "[text](<http://ex"])(
    "shows an unclosed link %j as written, with no link (scenario 4)",
    async (source) => {
      await renderWithApi(<Markdown source={`see ${source}`} />).view;
      expect(screen.queryAllByTestId("md-link")).toHaveLength(0);
      expect(allText()).toBe(`see ${source}`);
    },
  );

  it("still links a bare URL that does not follow a link's opening", async () => {
    await renderWithApi(<Markdown source="see http://e.x/a and [b](" />).view;
    expect(screen.getAllByTestId("md-link")).toHaveLength(1);
  });

  it("shows an unclosed emphasis as written (scenario 5)", async () => {
    await renderWithApi(<Markdown source="say **x" />).view;
    expect(allText()).toBe("say **x");
  });

  it("shows a header row as a paragraph until its delimiter row arrives (scenario 6)", async () => {
    const { view, rerender } = renderWithApi(<Markdown source={"| a | b |"} />);
    await view;
    expect(screen.queryByTestId("md-table")).toBeNull();
    expect(allText()).toBe("| a | b |");
    await act(async () => rerender(<Markdown source={"| a | b |\n|---|---|"} />));
    expect(screen.getByTestId("md-table")).toBeTruthy();
  });

  it("turns an earlier reference into a link when its definition arrives (refsKey)", async () => {
    const { view, rerender } = renderWithApi(<Markdown source={"see [y]\n\n"} />);
    await view;
    expect(screen.queryAllByTestId("md-link")).toHaveLength(0);
    await act(async () => rerender(<Markdown source={"see [y]\n\n[y]: https://e.x"} />));
    expect(screen.getAllByTestId("md-link")).toHaveLength(1);
    expect(screen.getByTestId("md-link")).toHaveTextContent("y");
  });
  it("shows a last line of 1 or 2 fence characters in a final text (a user message, a plan)", async () => {
    for (const source of ["~", "``"]) {
      const { view } = renderWithApi(<Markdown source={source} final />);
      const rendered = await view;
      expect(allText()).toBe(source);
      await rendered.unmount();
    }
  });
});
