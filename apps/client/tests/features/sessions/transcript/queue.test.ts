// The state machines of a waiting message's edit and take-back, and the shown hold (#3001, data-model.md).
import { ApiError } from "@micold/protocol";
import { appended, editBlock, editRefused, editRequest, holdOf, settled, shownEdit, startEdit, startTake, stillQueued, takeLost } from "../../../../src/features/sessions/transcript/queue";
import { busy, IDLE, input, refused, waits } from "../../../support/turnQueue";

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
