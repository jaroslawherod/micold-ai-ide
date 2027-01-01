// The state machines of a waiting message's edit and take-back, and the shown hold (#3001, data-model.md).
import { ApiError, type ContentEntry } from "@micold/protocol";
import { menuCommands } from "../../../../src/features/sessions/transcript/commands";
import { appended, commandRuns, editBlock, editRefused, editRequest, handedGroups, holdOf, offersInterrupt, offersSendAll, offersSendNow, settled, shownEdit, startEdit, startTake, stillQueued, takeLost, waitsForTurnEnd } from "../../../../src/features/sessions/transcript/queue";
import { busy, goes, handing, interrupting, IDLE, input, refused, waits } from "../../../support/turnQueue";

describe("edit of a waiting message", () => {
  const entry = waits(4, "fix it", "a.png", "b.png");

  it("starts from the text and pictures as listed, all kept", () => {
    expect(startEdit(entry)).toEqual({ entry: 4, text: "fix it", pictures: ["a.png", "b.png"], kept: [true, true], phase: "editing", failure: null });
  });

  it("sends the kept indexes and how many pictures the edit was made against", () => {
    expect(editRequest({ ...startEdit(entry), text: "do it", kept: [false, true] })).toEqual({ text: "do it", keep: [1], pictures: 2 });
  });

  it("cannot be saved with nothing left, or as a command of the terminal", () => {
    const edit = startEdit(entry);
    expect(editBlock({ ...edit, text: "  " })).toBeNull();
    expect(editBlock({ ...edit, text: "  ", kept: [false, false] })).toEqual({ why: "empty" });
    expect(editBlock({ ...edit, text: "/login now" })).toMatchObject({ why: "terminal", command: { name: "login" } });
    expect(editBlock({ ...edit, text: "/compact" })).toBeNull();
  });

  it("refuses what the session's own list marks for the terminal (#2351)", () => {
    const rows = menuCommands([{ name: "doctor", kind: "built_in", terminal_only: "cli" }]);
    expect(editBlock({ ...startEdit(entry), text: "/doctor" }, rows)).toMatchObject({ why: "terminal", command: { name: "doctor" } });
  });

  it("is gone when a known input of a live transcript does not list it, and only then", () => {
    const edit = startEdit(entry);
    expect(shownEdit(edit, input(busy(), false, entry), true).phase).toBe("editing");
    expect(shownEdit(edit, input(busy()), true).phase).toBe("gone");
    expect(shownEdit(edit, null, true).phase).toBe("editing");
    expect(shownEdit(edit, input(busy()), false).phase).toBe("editing");
    // The answer to the save says what became of it.
    expect(shownEdit({ ...edit, phase: "saving" }, input(busy()), true).phase).toBe("saving");
  });

  it("keeps the form as typed when the message changes elsewhere", () => {
    const edit = { ...startEdit(entry), text: "mine" };
    expect(shownEdit(edit, input(busy(), false, waits(4, "theirs", "a.png")), true)).toEqual(edit);
  });

  it("keeps the text on every refusal: gone, against the listed pictures, or as it was", () => {
    const edit = { ...startEdit(entry), text: "mine", kept: [true, false], phase: "saving" as const };
    expect(editRefused(edit, refused("queue_gone"), input(busy()))).toMatchObject({ text: "mine", phase: "gone" });
    expect(editRefused(edit, refused("queue_pictures_changed"), input(busy(), false, waits(4, "x", "b.png")))).toEqual({ entry: 4, text: "mine", pictures: ["b.png"], kept: [true], phase: "editing", failure: "refusal.queue.picturesChanged" });
    expect(editRefused(edit, new ApiError("timeout"), null)).toMatchObject({ text: "mine", kept: [true, false], phase: "editing", failure: "error.timeout" });
  });
});

describe("take-back of a waiting message", () => {
  const a = waits(1, "same", "p.png");
  const b = waits(2, "same", "p.png");

  it("is still queued by its id", () => {
    expect(stillQueued(startTake(a, [a, b]), [a])).toBe(true);
    expect(stillQueued(startTake(a, [a]), [waits(3, "other")])).toBe(false);
  });

  it("is still queued by as many equal messages as there were, under new ids", () => {
    const take = startTake(a, [a, b]);
    expect(take.equal).toBe(2);
    expect(stillQueued(take, [waits(11, "same", "p.png"), waits(12, "same", "p.png")])).toBe(true);
    expect(stillQueued(take, [waits(12, "same", "p.png")])).toBe(false);
    // Another picture, or another order of them, is another message.
    expect(stillQueued(startTake(a, [a]), [waits(11, "same", "q.png")])).toBe(false);
  });

  it("settles only on a known input of a live transcript that was opened after the answer was lost", () => {
    const lost = takeLost(startTake(a, [a]), new ApiError("unavailable"), 1)!;
    expect(lost.lost).toEqual({ reason: "error.unavailable", opened: 1 });
    expect(settled(lost, input(IDLE), true, 1)).toBe("wait");
    expect(settled(lost, input(IDLE), false, 2)).toBe("wait");
    expect(settled(lost, null, true, 2)).toBe("wait");
    expect(settled(lost, input(IDLE), true, 2)).toBe("taken");
    expect(settled(lost, input(IDLE, true, a), true, 2)).toBe("queued");
    // It was sent now meanwhile (#3218): the agent gets it, so it is not put back too.
    expect(settled(lost, handing(input(IDLE), goes(a.id, a.text)), true, 2)).toBe("handed");
    expect(settled(lost, handing(input(IDLE), goes(99, a.text)), true, 2)).toBe("taken");
    // While the answer may still come nothing is settled.
    expect(settled(startTake(a, [a]), input(IDLE), true, 2)).toBe("wait");
    // An open that came before the answer was lost says nothing of it.
    expect(settled(takeLost(startTake(a, [a]), new ApiError("timeout"), 2)!, input(IDLE), true, 2)).toBe("wait");
  });

  it.each([["timeout"], ["unavailable"], ["daemon_unreachable"], ["internal"], ["refused"]] as const)("does not take %s without a reason for a refusal", (code) => {
    expect(takeLost(startTake(a, [a]), new ApiError(code), 1)).not.toBeNull();
  });

  it("is refused only with the service's reason", () => {
    expect(takeLost(startTake(a, [a]), refused("queue_gone"), 1)).toBeNull();
    expect(takeLost(startTake(a, [a]), new Error("x"), 1)).not.toBeNull();
  });

  it("puts taken text after text typed meanwhile", () => {
    expect(appended("", "taken")).toBe("taken");
    expect(appended("typed", "taken")).toBe("typed\n\ntaken");
    expect(appended("typed", "")).toBe("typed");
  });
});

describe("the shown hold", () => {
  const q = waits(1, "a");
  it("is on hold when the daemon holds it or the agent does not run", () => {
    expect(holdOf(input(busy(), false, q), true)).toBe("none");
    expect(holdOf(input(IDLE, true, q), true)).toBe("held");
    expect(holdOf(input({ phase: "not_running" }, false, q), true)).toBe("stopped");
    expect(holdOf(input({ phase: "not_running" }, true, q), true)).toBe("stopped");
  });
  it("says nothing of an empty queue, an unknown input or a transcript that is not live", () => {
    expect(holdOf(input(IDLE, true), true)).toBe("none");
    expect(holdOf(null, true)).toBe("none");
    expect(holdOf(input(IDLE, true, q), false)).toBe("none");
  });
});

describe("Send now (#3218)", () => {
  const q = waits(1, "a");
  const command = { ...waits(2, "/compact"), between_turns: true };
  const NONE = { phase: "not_running" } as const;

  it("is offered on a waiting message with a turn open, or with the queue on hold", () => {
    expect(offersSendNow(q, handing(input(busy(), false, q)))).toBe(true);
    expect(offersSendNow(q, handing(input(busy(), true, q)))).toBe(true);
    expect(offersSendNow(q, handing(input(IDLE, true, q)))).toBe(true);
    // It is on its way by itself.
    expect(offersSendNow(q, handing(input(IDLE, false, q)))).toBe(false);
  });

  it("is not offered while the agent does not run, by an older daemon, or of an unknown input", () => {
    expect(offersSendNow(q, handing(input(NONE, true, q)))).toBe(false);
    expect(offersSendNow(q, input(busy(), false, q))).toBe(false);
    expect(offersSendNow(q, null)).toBe(false);
  });

  it("is not offered on a slash command during a turn, and the row says why", () => {
    expect(offersSendNow(command, handing(input(busy(), false, command)))).toBe(false);
    expect(waitsForTurnEnd(command, input(busy(), false, command))).toBe(true);
    expect(offersSendNow(command, handing(input(IDLE, true, command)))).toBe(true);
    expect(waitsForTurnEnd(command, input(IDLE, true, command))).toBe(false);
    expect(waitsForTurnEnd(q, input(busy(), false, q))).toBe(false);
  });

  it("is offered for all with a turn open and two or more waiting", () => {
    expect(offersSendAll(handing(input(busy(), false, q, waits(3, "b"))))).toBe(true);
    expect(offersSendAll(handing(input(busy(), true, q, command)))).toBe(true);
    expect(offersSendAll(handing(input(busy(), false, q), goes(3, "b")))).toBe(false);
    expect(offersSendAll(handing(input(IDLE, true, q, waits(3, "b"))))).toBe(false);
    expect(offersSendAll(input(busy(), false, q, waits(3, "b")))).toBe(false);
    expect(offersSendAll(null)).toBe(false);
  });

  const says = (view: Parameters<typeof handedGroups>[0], runs = false) => handedGroups(view, runs).map((g) => [g.says, g.messages.map((m) => m.id)]);

  it("says when a handed-over message is received: after the current command, or at the next pause", () => {
    expect(says(handing(input(busy()), goes(1, "a")), true)).toEqual([["queue.handed.command", [1]]]);
    expect(says(handing(input(busy()), goes(1, "a")), false)).toEqual([["queue.handed.pause", [1]]]);
  });

  it("says that it is received next once a stop was asked, or with no turn open", () => {
    for (const turn of [busy("asked"), busy("overdue"), IDLE]) expect(says(handing(input(turn), goes(1, "a"), goes(2, "b", "turn_end")), true)).toEqual([["queue.handed.next", [1, 2]]]);
  });

  it("says that the message whose own turn is open is received next", () => {
    expect(says(handing(input(busy()), goes(1, "a", "next"), goes(2, "b")), true)).toEqual([["queue.handed.next", [1]], ["queue.handed.command", [2]]]);
  });

  it("says that a message which cannot go in during the turn is received after it", () => {
    expect(says(handing(input(busy()), goes(1, "/compact", "turn_end")), true)).toEqual([["queue.handed.turnEnd", [1]]]);
  });

  it("says a sentence once above the messages in a row that share it", () => {
    expect(says(handing(input(busy()), goes(1, "a"), goes(2, "b"), goes(3, "/c", "turn_end"), goes(4, "d", "turn_end")), true)).toEqual([["queue.handed.command", [1, 2]], ["queue.handed.turnEnd", [3, 4]]]);
    expect(says(input(busy()))).toEqual([]);
    expect(says(null)).toEqual([]);
  });

  const entry = (seq: number, kind: ContentEntry["kind"], id?: string, rest: Partial<ContentEntry> = {}): ContentEntry => ({ seq, kind, role: "assistant", text: "Bash {}", ...(id ? { tool_use_id: id } : {}), ...rest }) as ContentEntry;

  it("takes a command as running while a call has no result and no request waits", () => {
    expect(commandRuns([entry(1, "tool_call", "t1")], false)).toBe(true);
    expect(commandRuns([entry(1, "tool_call", "t1")], true)).toBe(false);
    expect(commandRuns([entry(1, "tool_call", "t1"), entry(2, "tool_result", "t1")], false)).toBe(false);
    expect(commandRuns([entry(1, "tool_call", "t1"), entry(2, "tool_result", "t1"), entry(3, "tool_call", "t2")], false)).toBe(true);
    // A turn that ended before its result will not get one.
    expect(commandRuns([entry(1, "tool_call", "t1"), entry(2, "text", undefined, { turn_end: true })], false)).toBe(false);
    expect(commandRuns([], false)).toBe(false);
  });
});

describe("Interrupt and send now (#3218)", () => {
  const q = waits(2, "a");

  it("is offered with a turn open, on a waiting message and on a handed-over one", () => {
    const view = interrupting(input(busy(), false, q), goes(1, "b"));
    expect(offersInterrupt(view, q)).toBe(true);
    expect(offersInterrupt(view, goes(1, "b"))).toBe(true);
    expect(offersInterrupt(interrupting(input(busy("asked"), false, q)), q)).toBe(true);
  });

  it("is not offered on the message the turn was started for, which the worker receives next", () => {
    const opener = goes(1, "b", "next");
    expect(offersInterrupt(interrupting(input(busy(), false, q), opener), opener)).toBe(false);
  });

  it("is not offered without a turn, by a daemon that does not know it, or of an unknown input", () => {
    for (const view of [interrupting(input(IDLE, true, q)), interrupting(input({ phase: "not_running" }, true, q)), handing(input(busy(), false, q)), input(busy(), false, q), null]) expect(offersInterrupt(view, q)).toBe(false);
  });
});
