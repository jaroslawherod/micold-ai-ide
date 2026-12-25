// 2377 T027 (FR-012, FR-013, FR-004, US1 scenario 4): a code block copies its exact text through the
// platform clipboard and says how that went, and a closed block in a known language is colored with
// theme foreground roles as nested Text, never as HTML.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { Markdown } from "../../../../../src/features/sessions/transcript/markdown";
import { CodeBlock } from "../../../../../src/features/sessions/transcript/markdown/CodeBlock";
import * as highlighter from "../../../../../src/features/sessions/transcript/markdown/highlight";
import * as clipboard from "../../../../../src/platform/clipboard";
import { monoFamily } from "../../../../../src/platform/fonts";
import { buildTheme } from "../../../../../src/theme/buildTheme";
import { renderWithApi } from "../../../../support/renderWithApi";

const theme = buildTheme("light");
type Node = { type: string; props: Record<string, unknown> & { style?: unknown }; children: (Node | string)[] };
const styleOf = (el: { props: { style?: unknown } }) => StyleSheet.flatten(el.props.style as never) ?? {};
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const show = async (ui: React.ReactElement) => {
  await renderWithApi(ui).view;
};
/** Every host node under `root`, itself included. */
const nodes = (root: Node): Node[] => [root, ...root.children.flatMap((c) => (typeof c === "string" ? [] : nodes(c)))];
const block = () => screen.getByTestId("md-code-block") as unknown as Node;
/** The nested Text span whose own text is exactly `text`. */
const span = (text: string) => nodes(block()).find((n) => n !== block() && n.type === "Text" && n.children.join("") === text);

describe("CodeBlock copy", () => {
  afterEach(() => jest.restoreAllMocks());

  it("copies the block's exact text and says it was copied", async () => {
    const copy = jest.spyOn(clipboard, "copyText").mockResolvedValue(true);
    await show(<Markdown source={"```sh\nline one  \n\tline two\t\n```"} />);
    expect(screen.queryByTestId("md-code-feedback")).toBeNull();
    const action = screen.getByTestId("md-code-copy");
    expect(screen.getByRole("button", { name: "Copy" })).toBeTruthy();
    await press(action);
    expect(copy).toHaveBeenCalledTimes(1);
    expect(copy).toHaveBeenCalledWith("line one  \n\tline two\t");
    expect(screen.getByTestId("md-code-feedback")).toHaveTextContent("Copied.");
  });

  it("says the browser refused when the copy failed", async () => {
    jest.spyOn(clipboard, "copyText").mockResolvedValue(false);
    await show(<CodeBlock text="x" lang="ts" closed />);
    await press(screen.getByTestId("md-code-copy"));
    expect(screen.getByTestId("md-code-feedback")).toHaveTextContent(/Select the text and copy it yourself/);
  });

  it("keeps each block's feedback to itself", async () => {
    jest.spyOn(clipboard, "copyText").mockResolvedValue(true);
    await show(<Markdown source={"```\nfirst\n```\n\n```\nsecond\n```"} />);
    const copies = screen.getAllByTestId("md-code-copy");
    expect(copies).toHaveLength(2);
    await press(copies[1]!);
    const feedback = screen.getAllByTestId("md-code-feedback");
    expect(feedback).toHaveLength(1);
    expect(within(screen.getAllByTestId("md-code")[1]!).getByTestId("md-code-feedback")).toBeTruthy();
    expect(within(screen.getAllByTestId("md-code")[0]!).queryByTestId("md-code-feedback")).toBeNull();
  });
});

describe("CodeBlock copy feedback over time", () => {
  afterEach(() => jest.restoreAllMocks());

  it("clears the feedback when the block's text changes", async () => {
    jest.spyOn(clipboard, "copyText").mockResolvedValue(true);
    const { view, rerender } = renderWithApi(<CodeBlock text="one" closed={false} />);
    await view;
    await press(screen.getByTestId("md-code-copy"));
    expect(screen.getByTestId("md-code-feedback")).toHaveTextContent("Copied.");
    await act(async () => rerender(<CodeBlock text={"one\ntwo"} closed={false} />));
    expect(screen.queryByTestId("md-code-feedback")).toBeNull();
  });

  it("drops a copy still pending when the block's text changes (M3: a block that streams)", async () => {
    let finish: (ok: boolean) => void = () => {};
    jest.spyOn(clipboard, "copyText").mockReturnValue(new Promise<boolean>((resolve) => (finish = resolve)));
    const { view, rerender } = renderWithApi(<CodeBlock text="one" closed={false} />);
    await view;
    await press(screen.getByTestId("md-code-copy"));
    await act(async () => rerender(<CodeBlock text={"one\ntwo"} closed={false} />));
    await act(async () => finish(true));
    expect(screen.queryByTestId("md-code-feedback")).toBeNull();
  });
});

describe("CodeBlock highlighting", () => {
  afterEach(() => jest.restoreAllMocks());

  it("shows plain text when the highlighter throws", async () => {
    jest.spyOn(highlighter, "highlight").mockImplementation(() => {
      throw new Error("Could not highlight with Highlight.js");
    });
    await show(<CodeBlock lang="ts" closed text="const a = 1" />);
    expect(block().children).toEqual(["const a = 1"]);
  });

  it("colors highlight classes with theme foreground roles", async () => {
    await show(<CodeBlock lang="ts" closed text={'// note\nconst s: string = "str";\nconst n = 42, t = true;\nclass Foo {}'} />);
    const color = (text: string) => styleOf(span(text)!).color;
    expect(color("const")).toBe(theme.colors.primary);
    expect(color('"str"')).toBe(theme.colors.tertiary);
    expect(color("// note")).toBe(theme.colors.onSurfaceVariant);
    expect(styleOf(span("// note")!).fontStyle).toBe("italic");
    expect(color("42")).toBe(theme.colors.secondary);
    expect(color("true")).toBe(theme.colors.secondary);
    expect(color("Foo")).toBe(theme.colors.tertiary);
    expect(color("string")).toBe(theme.colors.tertiary);
    expect(styleOf(block()).color).toBe(theme.colors.onSurface);
  });

  it("colors diff additions and deletions with foreground roles, not diff fills", async () => {
    await show(<CodeBlock lang="diff" closed text={"+added\n-removed"} />);
    expect(styleOf(span("+added")!).color).toBe(theme.extraColors.success);
    expect(styleOf(span("-removed")!).color).toBe(theme.colors.error);
    for (const n of nodes(block())) {
      expect(styleOf(n).color).not.toBe(theme.extraColors.diffAdded);
      expect(styleOf(n).color).not.toBe(theme.extraColors.diffRemoved);
    }
  });

  it("lets an unmapped class inherit onSurface", async () => {
    await show(<CodeBlock lang="ts" closed text={"this.x = 1"} />);
    const self = span("this");
    expect(self).toBeTruthy();
    expect(styleOf(self!).color).toBeUndefined();
    expect(styleOf(block()).color).toBe(theme.colors.onSurface);
  });

  it.each([
    ["an open fence", "```ts\nconst a = 1\n"],
    ["an unknown language", "```cobol\nDISPLAY 'X'.\n```"],
    ["no language", "```\nconst a = 1\n```"],
    ["a block over 20,000 characters", `\`\`\`ts\n${"const a = 1;\n".repeat(1600)}\`\`\``],
  ])("shows %s as one plain mono Text", async (_, source) => {
    await show(<Markdown source={source} />);
    const own = nodes(block()).filter((n) => n.type === "Text");
    expect(own).toHaveLength(1);
    expect(block().children.every((c) => typeof c === "string")).toBe(true);
    expect(styleOf(block()).fontFamily).toBe(monoFamily);
  });

  it("names the block by its language", async () => {
    await show(<CodeBlock lang="rust" closed text="fn main() {}" />);
    expect(screen.getByLabelText("Code block, rust")).toBeTruthy();
  });

  it("creates no link and no HTML element from highlighted markup (FR-004)", async () => {
    await show(<CodeBlock lang="html" closed text={'<a href="https://e.x" onclick="x()">l</a><script>alert(1)</script><img src="https://e.x/i.png">'} />);
    const all = nodes(block());
    expect(all.length).toBeGreaterThan(3);
    for (const n of all) {
      expect(n.type).toBe("Text");
      expect(n.props.href).toBeUndefined();
      expect(n.props.onclick).toBeUndefined();
      expect(n.props.dangerouslySetInnerHTML).toBeUndefined();
    }
    expect(block()).toHaveTextContent('<a href="https://e.x" onclick="x()">l</a><script>alert(1)</script><img src="https://e.x/i.png">');
  });
});
