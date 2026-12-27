// 2376 T001 (FR-001 to FR-004, FR-006 to FR-008, FR-012, SC-004): the rules of the composer's input
// history: which transcript entries are in it, the texts sent from here that the transcript does not
// show yet, and the steps through it.
import { TextEncoder } from "node:util";
import type { ContentEntry } from "@micold/protocol";
import {
  addOwnSend,
  editShown,
  historyOf,
  removeOwnSend,
  settleOwnSends,
  shownText,
  stepDown,
  stepUp,
  touchShown,
  type Browsing,
  type OwnSend,
} from "../../../../src/features/sessions/transcript/inputHistory";

// jsdom has no TextEncoder; every browser does.
Object.assign(globalThis, { TextEncoder });

const said = (seq: number, text: string, more: Partial<ContentEntry> = {}): ContentEntry => ({ seq, role: "user", kind: "text", text, ...more });
const texts = (...all: string[]) => all.map((text, i) => said(i + 1, text));
const MAX = 64 * 1024;

const NOBODY_SENT = [
  "[Request interrupted by user]",
  "[Request interrupted by user for tool use]",
  "<local-command-stdout>Compacted</local-command-stdout>",
  "<local-command-caveat>Caveat</local-command-caveat>",
  "<bash-input>ls</bash-input>",
  "<bash-stdout>a</bash-stdout>",
  "<task-notification>\n<task-id>1</task-id>",
  "<system-reminder>be brief</system-reminder>",
  "<command-name>/compact</command-name>",
  "<command-message>compact</command-message>",
  "This session is being continued from a previous conversation that ran out of context.",
];

describe("the history of a transcript", () => {
  it("holds the texts sent to the session, oldest first and exactly as sent", () => {
    expect(historyOf([said(1, "a"), said(2, "reply", { role: "assistant" }), said(3, " b\n c ")], [])).toEqual(["a", " b\n c "]);
  });

  it.each<[string, ContentEntry]>([
    ["another kind", said(2, "ok", { kind: "tool_result" })],
    ["another role", said(2, "ok", { role: "system" })],
    ["a cut text", said(2, "ok", { truncated: true })],
    ["a subagent's line", said(2, "ok", { parent_tool_use_id: "toolu_1" })],
    ["a blank text", said(2, " \n ")],
  ])("leaves out %s", (_name, entry) => {
    expect(historyOf([said(1, "a"), entry], [])).toEqual(["a"]);
  });

  it.each(NOBODY_SENT)("leaves out a text nobody sent: %s", (text) => {
    expect(historyOf([said(1, "a"), said(2, text)], [])).toEqual(["a"]);
  });

  it("keeps such a form in the middle of a message", () => {
    expect(historyOf(texts("why <bash-input>?"), [])).toEqual(["why <bash-input>?"]);
  });

  it("keeps /compact as typed and as picked, without the CLI's own lines about it (US3-5)", () => {
    const entries = texts("a", "/compact", "<command-name>/compact</command-name>", "<local-command-stdout>Compacted</local-command-stdout>");
    expect(historyOf(entries, [])).toEqual(["a", "/compact"]);
    expect(historyOf(texts("/compact "), [])).toEqual(["/compact "]);
  });

  it("counts equal neighbours once, also when a left-out line is between them", () => {
    expect(historyOf([...texts("a", "a", "b"), said(4, "x", { role: "assistant" }), said(5, "b"), said(6, "a")], [])).toEqual(["a", "b", "a"]);
  });

  it("holds line breaks as a text field does: one character each", () => {
    expect(historyOf(texts("a\r\nb", "a\nb", "c\rd"), [])).toEqual(["a\nb", "c\nd"]);
  });
});

describe("texts sent from here", () => {
  /** What the composer does: each send notes the newest entry it held. */
  const sendAll = (after: ContentEntry | undefined, ...all: string[]) => all.reduce<readonly OwnSend[]>((own, text, id) => addOwnSend(own, { id, text, after }), []);

  it("are the newest until the transcript shows them, and then not twice (FR-003)", () => {
    const held = texts("a");
    const own = sendAll(held[0], "b");
    expect(historyOf(held, own)).toEqual(["a", "b"]);
    const shown = [...held, said(2, "b"), said(3, "c")];
    const left = settleOwnSends(own, shown);
    expect(left).toEqual([]);
    expect(historyOf(shown, left)).toEqual(["a", "b", "c"]);
  });

  it("are not added when the transcript would not hold them whole, or as sent", () => {
    expect(sendAll(undefined, "x".repeat(MAX))).toHaveLength(1);
    expect(sendAll(undefined, "x".repeat(MAX + 1))).toEqual([]);
    // Three bytes each in UTF-8: fewer characters than the limit, more bytes.
    expect(sendAll(undefined, "€".repeat(MAX / 2))).toEqual([]);
    for (const text of NOBODY_SENT) expect(sendAll(undefined, text)).toEqual([]);
  });

  it("are not settled by an equal entry that was there before", () => {
    const held = texts("x", "y");
    const own = sendAll(held[1], "x");
    expect(settleOwnSends(own, held)).toBe(own);
    expect(historyOf(held, own)).toEqual(["x", "y", "x"]);
  });

  it("are not settled by an entry that is not in the history", () => {
    const own = sendAll(undefined, "x");
    expect(settleOwnSends(own, [said(1, "x", { role: "assistant" }), said(2, "x", { parent_tool_use_id: "toolu_1" })])).toBe(own);
  });

  it("stay three messages when x, y, x arrive one by one", () => {
    let held = texts("a");
    let own = sendAll(held[0], "x", "y", "x");
    expect(historyOf(held, own)).toEqual(["a", "x", "y", "x"]);
    for (const text of ["x", "y", "x"]) {
      held = [...held, said(held.length + 1, text)];
      own = settleOwnSends(own, held);
      expect(historyOf(held, own)).toEqual(["a", "x", "y", "x"]);
      // A second look at the same entries settles nothing more.
      expect(settleOwnSends(own, held)).toBe(own);
    }
    expect(own).toEqual([]);
  });

  it("stay three messages when x, y, x arrive together", () => {
    const held = texts("a");
    const shown = [...held, said(2, "x"), said(3, "y"), said(4, "x")];
    const own = settleOwnSends(sendAll(held[0], "x", "y", "x"), shown);
    expect(own).toEqual([]);
    expect(historyOf(shown, own)).toEqual(["a", "x", "y", "x"]);
  });

  it("are looked for in the whole transcript once a reopen replaced it", () => {
    const held = [said(41, "a"), said(42, "b")];
    const own = sendAll(held[1], "c");
    const reopened = texts("a", "b", "c");
    expect(settleOwnSends(own, reopened)).toEqual([]);
    expect(settleOwnSends(own, texts("a", "b"))).toBe(own);
  });

  it("keep their order when the entry comes before the answer: x and then c", () => {
    // `x` is noted at Send, so its entry settles it while the answer is still awaited.
    let own = sendAll(undefined, "x");
    const held = texts("x");
    own = settleOwnSends(own, held);
    own = addOwnSend(own, { id: 1, text: "c", after: held[0] });
    expect(historyOf(held, own)).toEqual(["x", "c"]);
  });

  it("give way to a message sent later once that one's entry arrives (US1-3)", () => {
    const held = texts("a");
    const own = sendAll(held[0], "queued", "later", "last");
    const withLater = [...held, said(2, "later")];
    const left = settleOwnSends(own, withLater);
    expect(historyOf(withLater, left)).toEqual(["a", "queued", "later", "last"]);
    const withLast = [...withLater, said(3, "reply", { role: "assistant" }), said(4, "last")];
    const queued = settleOwnSends(left, withLast);
    expect(historyOf(withLast, queued)).toEqual(["a", "queued", "later", "last"]);
    // A second look changes nothing, and what is sent next is the newest.
    expect(settleOwnSends(queued, withLast)).toBe(queued);
    expect(historyOf(withLast, addOwnSend(queued, { id: 9, text: "z", after: withLast.at(-1) }))).toEqual(["a", "queued", "later", "last", "z"]);
  });

  it("move to their own entry when it arrives after that of a later message", () => {
    const own = sendAll(undefined, "queued", "later");
    const withLater = texts("later");
    const both = texts("later", "queued");
    const left = settleOwnSends(settleOwnSends(own, withLater), both);
    expect(left).toEqual([]);
    expect(historyOf(both, left)).toEqual(["later", "queued"]);
  });

  it("give way to an equal message sent later, which the next equal entry then settles", () => {
    const withLater = texts("later");
    let own = settleOwnSends(sendAll(undefined, "queued", "later"), withLater);
    own = addOwnSend(own, { id: 2, text: "queued", after: withLater[0] });
    expect(historyOf(withLater, own)).toEqual(["queued", "later", "queued"]);
    const all = texts("later", "queued", "elsewhere");
    own = settleOwnSends(own, all);
    expect(own).toEqual([]);
    expect(historyOf(all, own)).toEqual(["later", "queued", "elsewhere"]);
  });

  it("are dropped when a reopen replaced the entry they were placed before, unless it shows them", () => {
    const left = settleOwnSends(sendAll(undefined, "queued", "later"), texts("later"));
    expect(settleOwnSends(left, texts("later"))).toEqual([]);
    expect(historyOf(texts("later"), left)).toEqual(["later"]);
    expect(settleOwnSends(left, texts("queued", "later"))).toEqual([]);
  });

  it("are gone once refused, and only the refused one", () => {
    const both = sendAll(undefined, "x", "x");
    expect(removeOwnSend(both, 1)).toEqual([{ id: 0, text: "x", after: undefined }]);
  });

  it("are gone once refused also when an equal one was settled while the answer was awaited", () => {
    const both = sendAll(undefined, "x", "x");
    const held = texts("x");
    expect(removeOwnSend(settleOwnSends(both, held), 1)).toEqual([]);
  });
});

describe("steps", () => {
  const history = ["a", "b", "c"];
  const up = (from: Browsing | null, field = "dr") => stepUp(from, field, history)!;

  it("Up shows the newest and keeps the draft; with no history nothing starts", () => {
    const b = up(null);
    expect(b).toMatchObject({ at: 2, draft: "dr", untouched: true });
    expect(shownText(b)).toBe("c");
    expect(stepUp(null, "dr", [])).toBeNull();
  });

  it("Up steps to older ones and stays on the oldest", () => {
    const oldest = up(up(up(null)));
    expect(shownText(oldest)).toBe("a");
    expect(up(oldest)).toBe(oldest);
  });

  it("Down steps to newer ones and ends on the draft", () => {
    const b = stepDown(up(up(null)))!;
    expect(shownText(b)).toBe("c");
    expect(b.untouched).toBe(true);
    expect(b.draft).toBe("dr");
    expect(stepDown(b)).toBeNull();
  });

  it("an edit stays with its message until browsing ends, and leaves the history alone (FR-008)", () => {
    const edited = editShown(up(null), "c2");
    expect(edited.untouched).toBe(false);
    expect(shownText(edited)).toBe("c2");
    const back = stepDown(up(edited, "c2"))!;
    expect(shownText(back)).toBe("c2");
    expect(back.untouched).toBe(true);
    expect(back.draft).toBe("dr");
    expect(history).toEqual(["a", "b", "c"]);
    expect(shownText(up(null))).toBe("c");
  });

  it("an edit to nothing is an edit", () => {
    expect(shownText(editShown(up(null), ""))).toBe("");
  });

  it("a moved caret ends `untouched` until the next step (FR-006)", () => {
    const moved = touchShown(up(null));
    expect(moved.untouched).toBe(false);
    expect(shownText(moved)).toBe("c");
    expect(touchShown(moved)).toBe(moved);
    expect(up(moved).untouched).toBe(true);
  });

  it("does not shift when messages arrive (FR-012)", () => {
    const b = up(null);
    const older = stepUp(b, "c", ["a", "b", "c", "new"])!;
    expect(shownText(older)).toBe("b");
    expect(stepDown(stepDown(older)!)).toBeNull();
  });
});

it("the first Up over 5,000 entries with 1,000 messages takes under 100 ms (SC-004)", () => {
  const entries = Array.from({ length: 5000 }, (_, i) => (i % 5 === 0 ? said(i + 1, `message ${i} ${"x".repeat(200)}`) : said(i + 1, "reply", { role: "assistant" })));
  const own = addOwnSend([], { id: 0, text: "newest", after: entries.at(-1) });
  const start = performance.now();
  const b = stepUp(null, "", historyOf(entries, settleOwnSends(own, entries)));
  const took = performance.now() - start;
  expect(b && shownText(b)).toBe("newest");
  expect(b!.texts).toHaveLength(1001);
  expect(took).toBeLessThan(100);
});
