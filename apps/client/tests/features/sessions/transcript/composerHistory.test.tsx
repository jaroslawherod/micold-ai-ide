// 2376 T008 to T010: Up and Down in the composer step through the messages sent to the session, keep the
// draft, and leave the other uses of the arrows alone. Native host components have no layout, so a line
// here ends at a line break; composer-history.spec.ts holds wrapped text and real key presses.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type ContentEntry, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Composer } from "../../../../src/features/sessions/transcript/Composer";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("../../../../src/platform/composerKeys", () => ({ enterSends: jest.fn(() => true) }));

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2]);
const settle = () =>
  act(async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  });

const said = (seq: number, text: string): ContentEntry => ({ seq, role: "user", kind: "text", text });
const transcript = (...texts: string[]) => texts.map((text, i) => said(i + 1, text));

const box = () => screen.getByLabelText("Prompt");
const shown = () => box().props.value as string;
const type = (text: string) => act(async () => fireEvent.changeText(box(), text));
const select = (start: number, end = start) => act(async () => fireEvent(box(), "selectionChange", { nativeEvent: { selection: { start, end } } }));
/** Presses a key; whether the composer took it from the browser. */
async function press(key: string, more: Record<string, unknown> = {}): Promise<boolean> {
  const preventDefault = jest.fn();
  await act(async () => fireEvent(box(), "keyPress", { nativeEvent: { key, ...more }, preventDefault }));
  await settle();
  return preventDefault.mock.calls.length > 0;
}
const up = () => press("ArrowUp");
const down = () => press("ArrowDown");
/** Presses each key and gives what the field shows after each. */
async function walk(...keys: ("up" | "down")[]) {
  const seen: string[] = [];
  for (const key of keys) {
    await (key === "up" ? up() : down());
    seen.push(shown());
  }
  return seen;
}

interface Options {
  enabled?: boolean;
  connected?: boolean;
  /** Answers each prompt; by default it is accepted. */
  answer?: () => Promise<void>;
}

/** A composer over `entries`; `arrive` shows later ones. */
async function open(entries: ContentEntry[], { enabled = true, connected = true, answer = async () => undefined }: Options = {}) {
  const mock = createMockApi();
  const sent: { text: string; pictures: number }[] = [];
  mock.api.orchestrator.sendPrompt = (_ref, text, images) => {
    sent.push({ text, pictures: images?.length ?? 0 });
    return answer();
  };
  const ui = (now: ContentEntry[]) => (
    <Composer daemon={daemonId("d1")} sessionId={sessionId("s1")} enabled={enabled} connected={connected} entries={now} pickFiles={async () => [{ name: "a.png", bytes: PNG }]} />
  );
  const { view, rerender } = renderWithApi(ui(entries), mock);
  await view;
  return { sent, arrive: (now: ContentEntry[]) => act(async () => void (await rerender(ui(now)))) };
}
const attach = async () => {
  await act(async () => fireEvent.press(screen.getByTestId("composer-attach")));
  await settle();
};

beforeEach(() => localeStore.getState().setLocale("en"));

describe("US1: recalling a sent message", () => {
  it("3: an edited message is sent as edited and is then the newest", async () => {
    const { sent } = await open(transcript("a", "b"));
    await up();
    await type("b2");
    await press("Enter");
    expect(sent.map((s) => s.text)).toEqual(["b2"]);
    expect(shown()).toBe("");
    expect(await walk("up", "up", "up")).toEqual(["b2", "b", "a"]);
  });

  it("5: the transcript view gives its own session's messages, also once it ended", async () => {
    const mock = createMockApi();
    let emit: (e: TranscriptEvent) => void = () => undefined;
    mock.api.orchestrator.openTranscript = () => ({ close: () => undefined, onEvent: (cb) => ((emit = cb), () => undefined) });
    const { view } = renderWithApi(<TranscriptView daemon={daemonId("d1")} project={projectId("p1")} sessionId={sessionId("s9")} />, mock);
    await view;
    await settle();
    expect(await walk("up")).toEqual([""]);
    await act(async () => emit({ type: "opened", entries: transcript("a", "b") }));
    expect(await walk("up", "up", "up", "down")).toEqual(["b", "a", "a", "b"]);
    await act(async () => emit({ type: "closed" }));
    expect(await walk("up")).toEqual(["a"]);
  });

  it("6: a message sent with a picture is recalled without it", async () => {
    const { sent } = await open([]);
    await attach();
    await type("look");
    await press("Enter");
    expect(sent).toEqual([{ text: "look", pictures: 1 }]);
    expect(await walk("up")).toEqual(["look"]);
    expect(screen.queryByTestId("composer-picture")).toBeNull();
  });

  it("7: with nothing sent, or the transcript not loaded, Up is the browser's", async () => {
    await open([]);
    expect(await up()).toBe(false);
    await type("dr");
    expect(await up()).toBe(false);
    expect(shown()).toBe("dr");
  });

  it("a sent message is recalled before the transcript shows it, and once after", async () => {
    const { arrive } = await open(transcript("a"));
    await type("b");
    await press("Enter");
    expect(await walk("up", "up", "down", "down")).toEqual(["b", "a", "b", ""]);
    await arrive(transcript("a", "b"));
    expect(await walk("up", "up", "down", "down")).toEqual(["b", "a", "b", ""]);
    // Settled by its entry: a later message from elsewhere is newer than it.
    await arrive(transcript("a", "b", "c"));
    expect(await walk("up", "up", "up")).toEqual(["c", "b", "a"]);
  });

  it("a sent message the transcript never shows does not stay ahead of later ones", async () => {
    const { arrive } = await open(transcript("a"));
    for (const text of ["queued", "later"]) {
      await type(text);
      await press("Enter");
    }
    await arrive(transcript("a", "later"));
    expect(await walk("up", "up", "up")).toEqual(["later", "queued", "a"]);
  });

  it("Alt+Enter adds its line at the caret of a recalled text sent with CR LF", async () => {
    await open(transcript("a\r\nb"));
    expect(await walk("up")).toEqual(["a\nb"]);
    // The field counts a line break as one character, and so do the offsets it reports.
    await select(3);
    await press("Enter", { altKey: true });
    expect(shown()).toBe("a\nb\n");
  });

  it("the oldest message keeps the key and the caret", async () => {
    await open(transcript("a"));
    await up();
    expect(await up()).toBe(true);
    expect(shown()).toBe("a");
    expect(box().props.selection).toEqual({ start: 1, end: 1 });
  });

  it("text from the large editor and the command list is an edit: browsing goes on (FR-008)", async () => {
    await open(transcript("a", "/", "b"));
    await type("dr");
    await up();
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
    await act(async () => fireEvent.press(screen.getByTestId("composer-menu-expand")));
    await act(async () => fireEvent.changeText(screen.getByTestId("large-editor-input"), "b from the editor"));
    await act(async () => fireEvent.press(screen.getByTestId("large-editor-done")));
    expect(shown()).toBe("b from the editor");
    expect(await walk("up", "down")).toEqual(["/", "b from the editor"]);
    await up();
    await type("/co");
    await press("Enter");
    expect(shown()).toBe("/compact ");
    expect(await walk("up", "down", "down", "down")).toEqual(["a", "/compact ", "b from the editor", "dr"]);
  });

  it("messages held are recalled while disconnected, and not sent", async () => {
    const { sent } = await open(transcript("a"), { enabled: false, connected: false });
    expect(await walk("up")).toEqual(["a"]);
    await press("Enter");
    expect(sent).toEqual([]);
    expect(shown()).toBe("a");
  });

  it("the line about a command that only a terminal takes goes away with the text it was about", async () => {
    await open(transcript("a"));
    await type("/mcp now");
    await press("Enter");
    expect(screen.getByRole("alert")).toBeTruthy();
    await up();
    expect(shown()).toBe("a");
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("US2: the draft is kept", () => {
  it("3: pictures stay attached while browsing", async () => {
    await open(transcript("a", "b"));
    await type("dr");
    await attach();
    expect(await walk("up", "up", "down", "down")).toEqual(["b", "a", "b", "dr"]);
    expect(screen.getAllByTestId("composer-picture")).toHaveLength(1);
  });

  it("4: an edit is kept beside the draft", async () => {
    await open(transcript("a", "b"));
    await type("dr");
    await up();
    await type("b2");
    expect(await walk("up", "down", "down", "down")).toEqual(["a", "b2", "dr", "dr"]);
    expect(await walk("up")).toEqual(["b"]);
  });

  it("5: a restored draft of several lines leaves the arrows to the browser again", async () => {
    await open(transcript("a", "b"));
    await type("one\ntwo\nthree");
    await select(0);
    expect(await walk("up", "down")).toEqual(["b", "one\ntwo\nthree"]);
    expect(box().props.selection).toEqual({ start: 13, end: 13 });
    expect(await up()).toBe(false);
    expect(await down()).toBe(false);
    expect(shown()).toBe("one\ntwo\nthree");
  });

  it("6: an accepted message takes the pictures along and drops the draft", async () => {
    const { sent } = await open(transcript("a", "b"));
    await type("dr");
    await attach();
    await up();
    await press("Enter");
    expect(sent).toEqual([{ text: "b", pictures: 1 }]);
    expect(shown()).toBe("");
    expect(screen.queryByTestId("composer-picture")).toBeNull();
    expect(await down()).toBe(false);
    expect(shown()).toBe("");
  });

  it("7: a refused message stays, is not in the history, and Down reaches the draft", async () => {
    await open(transcript("a", "b"), { answer: () => Promise.reject(new ApiError("refused")) });
    await type("dr");
    await up();
    await type("b2");
    await press("Enter");
    expect(shown()).toBe("b2");
    expect(await walk("down")).toEqual(["dr"]);
    expect(await walk("up", "up")).toEqual(["b", "a"]);
  });

  it("8: a message that arrives while browsing is there the next time", async () => {
    const { arrive } = await open(transcript("a", "b"));
    await up();
    await arrive(transcript("a", "b", "c"));
    expect(await walk("up", "down", "down", "up")).toEqual(["a", "b", "", "c"]);
  });

  it("the arrows leave the text alone while a message is being sent (FR-010)", async () => {
    let refuse: (e: Error) => void = () => undefined;
    await open(transcript("a", "b"), { answer: () => new Promise((_, reject) => (refuse = reject)) });
    await type("dr");
    await up();
    await press("Enter");
    expect(await up()).toBe(false);
    expect(await down()).toBe(false);
    expect(shown()).toBe("b");
    await act(async () => refuse(new ApiError("refused")));
    await settle();
    expect(await walk("down")).toEqual(["dr"]);
  });
});

describe("US3: the arrows keep their other jobs", () => {
  it("1, 3: off the first or last line the key is the browser's", async () => {
    await open(transcript("a", "one\ntwo\nthree"));
    await type("x\ny\nz");
    await select(5);
    expect(await up()).toBe(false);
    await select(2);
    expect(await up()).toBe(false);
    expect(shown()).toBe("x\ny\nz");
    await select(1);
    expect(await up()).toBe(true);
    expect(shown()).toBe("one\ntwo\nthree");
    await select(1);
    expect(await down()).toBe(false);
    expect(shown()).toBe("one\ntwo\nthree");
    await select(9);
    expect(await down()).toBe(true);
    expect(shown()).toBe("x\ny\nz");
  });

  it("a recalled message of several lines steps on until its caret moved, also back to the end", async () => {
    const long = "one\ntwo\nthree";
    await open(transcript("a", long, "b"));
    expect(await walk("up", "up", "up", "down")).toEqual(["b", long, "a", long]);
    // The report of the step itself: the caret is at the end.
    await select(long.length);
    expect(await walk("up", "down")).toEqual(["a", long]);
    await select(long.length - 1);
    await select(long.length);
    expect(await up()).toBe(false);
    expect(shown()).toBe(long);
  });

  it("Down is the browser's while not browsing", async () => {
    await open(transcript("a"));
    expect(await down()).toBe(false);
  });

  it("4: the open command list keeps the arrows", async () => {
    await open(transcript("a"));
    await type("/co");
    expect(await down()).toBe(true);
    expect(shown()).toBe("/co");
    expect(screen.getByTestId("command-row-context").props.accessibilityState).toMatchObject({ selected: true });
    await up();
    expect(shown()).toBe("/co");
  });

  it("5: a recalled command keeps the list closed, and typing opens it, also for the same text", async () => {
    await open(transcript("a", "/compact"));
    await up();
    expect(shown()).toBe("/compact");
    expect(screen.queryByTestId("command-palette")).toBeNull();
    expect(await walk("up", "down")).toEqual(["a", "/compact"]);
    await type("/compac");
    expect(screen.getByTestId("command-palette")).toBeTruthy();
    await type("/compact");
    expect(screen.getByTestId("command-palette")).toBeTruthy();
  });

  it("6: a composing IME keeps the arrows", async () => {
    await open(transcript("a"));
    expect(await press("ArrowUp", { isComposing: true })).toBe(false);
    expect(await press("ArrowUp", { keyCode: 229 })).toBe(false);
    expect(shown()).toBe("");
  });

  it.each(["shiftKey", "ctrlKey", "altKey", "metaKey"])("7: with %s the key is the browser's", async (mod) => {
    await open(transcript("a", "b"));
    expect(await press("ArrowUp", { [mod]: true })).toBe(false);
    expect(shown()).toBe("");
    await up();
    expect(await press("ArrowUp", { [mod]: true })).toBe(false);
    expect(await press("ArrowDown", { [mod]: true })).toBe(false);
    expect(shown()).toBe("b");
  });

  it("with text selected the key is the browser's", async () => {
    await open(transcript("a", "b"));
    await type("dr");
    await select(0, 2);
    expect(await up()).toBe(false);
    await select(2);
    await up();
    await select(0, 1);
    expect(await up()).toBe(false);
    expect(await down()).toBe(false);
    expect(shown()).toBe("b");
  });

  it("a caret the field reports is not put back in it, one the composer places is", async () => {
    await open(transcript("a", "b"));
    await type("one\ntwo");
    await select(5);
    expect(box().props.selection).toBeUndefined();
    await press("Enter", { altKey: true });
    expect(shown()).toBe("one\nt\nwo");
    expect(box().props.selection).toEqual({ start: 6, end: 6 });
    await select(6);
    expect(box().props.selection).toBeUndefined();
  });
});
