// 2377 T041 (FR-009, FR-013, SC-004, SC-007, US4 scenarios 1 and 2, research R3 and R4): in a long
// transcript only the changed message is lexed and rendered again, and a finished fence is
// highlighted once while later text of its message streams in.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { Markdown } from "../../../../../src/features/sessions/transcript/markdown";
import * as blocks from "../../../../../src/features/sessions/transcript/markdown/blocks";
import * as highlighter from "../../../../../src/features/sessions/transcript/markdown/highlight";
import * as lex from "../../../../../src/features/sessions/transcript/markdown/lex";
import { renderWithApi } from "../../../../support/renderWithApi";

// `useMemo` is wrapped, not spied on: the component files import it by name, and a spy on the module
// object would not reach them.
jest.mock("react", () => {
  const actual = jest.requireActual<typeof import("react")>("react");
  return { ...actual, useMemo: jest.fn(actual.useMemo) };
});

// 500 messages mounted at once.
jest.setTimeout(60_000);

function Transcript({ texts }: { texts: string[] }) {
  return (
    <>
      {texts.map((text, i) => (
        <Markdown key={i} source={text} />
      ))}
    </>
  );
}

describe("Markdown in a long transcript", () => {
  afterEach(() => jest.restoreAllMocks());

  it("lexes and renders only the changed message of 500 (SC-004, scenario 1)", async () => {
    const texts = Array.from({ length: 500 }, (_, i) => `Message ${i} with **bold** and \`code\`.\n\n- item ${i}`);
    const { view, rerender } = renderWithApi(<Transcript texts={texts} />);
    await view;
    const lexed = jest.spyOn(lex, "lexSafely");
    const rendered = jest.spyOn(blocks, "renderBlock");
    const before = screen.getByText("item 249");
    const next = [...texts];
    next[250] = "Changed *now*.";
    await act(async () => rerender(<Transcript texts={next} />));
    expect(lexed).toHaveBeenCalledTimes(1);
    expect(lexed).toHaveBeenCalledWith("Changed *now*.");
    expect(rendered.mock.calls.map((call) => call[0].raw)).toEqual(["Changed *now*."]);
    // A neighbor's host node survived the update: same instance, not a remount.
    expect(screen.getByText("item 249")).toBe(before);
  });

  it("renders nothing again when the parent re-renders with equal text (scenario 2)", async () => {
    const texts = Array.from({ length: 500 }, (_, i) => `Message ${i}`);
    const { view, rerender } = renderWithApi(<Transcript texts={texts} />);
    await view;
    const lexed = jest.spyOn(lex, "lexSafely");
    const rendered = jest.spyOn(blocks, "renderBlock");
    const before = screen.getByText("Message 100");
    await act(async () => rerender(<Transcript texts={texts.map((t) => `${t}`)} />));
    expect(screen.getByText("Message 100")).toBe(before);
    expect(lexed).not.toHaveBeenCalled();
    expect(rendered).not.toHaveBeenCalled();
  });

  it("does not run the component body again for equal props (the memo on Markdown)", async () => {
    const texts = Array.from({ length: 20 }, (_, i) => `Message ${i}`);
    const { view, rerender } = renderWithApi(<Transcript texts={texts} />);
    await view;
    // `Markdown` keeps its lexed tokens in a `useMemo` keyed by `[source, final]`: such a call is the
    // body running (the providers' own memos have other dependencies).
    const bodies = jest.mocked(React.useMemo);
    bodies.mockClear();
    await act(async () => rerender(<Transcript texts={texts.map((t) => `${t}`)} />));
    expect(bodies.mock.calls.filter(([, deps]) => deps?.length === 2 && typeof deps[0] === "string" && typeof deps[1] === "boolean")).toHaveLength(0);
  });

  it("highlights a finished fence once while later text streams in (SC-007)", async () => {
    const highlight = jest.spyOn(highlighter, "highlight");
    const fence = "```ts\nconst a = 1;\n```\n\n";
    const tail = "Then some more text, a word at a time.";
    const { view, rerender } = renderWithApi(<Markdown source={fence} />);
    await view;
    for (let n = 1; n <= tail.length; n++) {
      await act(async () => rerender(<Markdown source={fence + tail.slice(0, n)} />));
    }
    expect(highlight).toHaveBeenCalledTimes(1);
    expect(highlight).toHaveBeenCalledWith("ts", "const a = 1;");
  });
});
