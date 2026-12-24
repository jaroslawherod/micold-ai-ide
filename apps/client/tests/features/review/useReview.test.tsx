// #2061 M5f1 T135: a location's review entry over the mock API: read on open, each write replaces it
// with the entry read after it, a refused write keeps it and names its reason, writes run one at a
// time, and an answer for a location the user has left is dropped.
import React from "react";
import { act } from "@testing-library/react-native";
import { ApiError, type Location, type Project, type ReviewEntry } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SENDING_POLL_MS, useReview, type Review } from "../../../src/features/review/useReview";
import { renderWithApi } from "../../support/renderWithApi";

const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false } as unknown as Location;
const root = { id: "d1-p1-l1", projectId: "d1-p1", name: "Default", branch: "main", isDefault: true } as unknown as Location;

const probe: { review?: Review } = {};
function Probe({ location, pr }: { location: Location; pr?: number }) {
  probe.review = useReview(project, location, pr);
  return null;
}
const review = () => probe.review!;
const entry = (): ReviewEntry => {
  const state = review().state;
  if (state.kind !== "ready") throw new Error(`not ready: ${state.kind}`);
  return state.entry;
};
const line = { side: "new" as const, line: 2, text: "run(2);" };

async function open(mock = createMockApi(), location = worktree, pr?: number) {
  const rendered = renderWithApi(<Probe location={location} pr={pr} />, mock);
  await rendered.view;
  await act(async () => {});
  await act(async () => {});
  return rendered;
}

describe("useReview (#2061 M5f1)", () => {
  it("reads the entry when it opens", async () => {
    await open();
    expect(entry()).toEqual({ comments: [], sending: false, marks: [] });
  });

  it("shows a failed read by its reason", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => {
      throw new ApiError("daemon_unreachable");
    };
    await open(mock);
    expect(review().state).toEqual({ kind: "failed", reason: "error.daemonUnreachable" });
  });

  it("adds a comment on a line, then edits and deletes the draft", async () => {
    await open();
    await act(async () => {
      expect(await review().add("src/app.ts", line, "  Why 2?  ")).toBe(true);
    });
    const [added] = entry().comments;
    expect(added).toMatchObject({ path: "src/app.ts", side: "new", start: 2, end: 2, quote: ["run(2);"], text: "Why 2?", status: "draft" });
    await act(async () => {
      await review().setText(added!.id, "Why not 3?");
    });
    expect(entry().comments[0]!.text).toBe("Why not 3?");
    await act(async () => {
      await review().remove(added!.id);
    });
    expect(entry().comments).toEqual([]);
  });

  it("marks and unmarks a file reviewed", async () => {
    await open();
    await act(async () => {
      await review().setReviewed("src/app.ts", true);
    });
    expect(entry().marks).toEqual([{ path: "src/app.ts", current: true }]);
    await act(async () => {
      await review().setReviewed("src/app.ts", false);
    });
    expect(entry().marks).toEqual([]);
  });

  it("keeps the entry and names the reason of a refused write", async () => {
    await open(createMockApi(), root);
    await act(async () => {
      expect(await review().setReviewed("not/changed.ts", true)).toBe(false);
    });
    expect(review().error).toBe("refusal.notChanged");
    expect(entry().marks).toEqual([]);
    await act(async () => {
      await review().add("notes.txt", { side: "new", line: 1, text: "x" }, "fine");
    });
    expect(review().error).toBeUndefined();
  });

  it("sends the drafts and clears the sent comments", async () => {
    await open();
    await act(async () => {
      await review().add("src/app.ts", line, "one");
    });
    await act(async () => {
      expect(await review().send()).toBe(true);
    });
    expect(entry().comments.map((c) => c.status)).toEqual(["sent"]);
    await act(async () => {
      await review().clearSent();
    });
    expect(entry().comments).toEqual([]);
  });

  it("marks a sent comment by hand and discards one source's drafts (#2061 M5f3)", async () => {
    await open();
    await act(async () => {
      await review().add("src/app.ts", line, "one");
    });
    await act(async () => {
      await review().send();
    });
    await act(async () => {
      await review().add("src/app.ts", { side: "new", line: 3, text: "", range: { start: 2, quote: ["run(2);", ""] } }, "two lines");
    });
    expect(entry().comments.map((c) => [c.status, c.start, c.end, c.quote])).toEqual([
      ["sent", line.line, line.line, [line.text]],
      ["draft", 2, 3, ["run(2);", ""]],
    ]);
    await act(async () => {
      expect(await review().mark(entry().comments[0]!.id, "answered", "")).toBe(false);
    });
    expect(review().error).toBe("refusal.invalidInput");
    await act(async () => {
      expect(await review().mark(entry().comments[0]!.id, "answered", "done")).toBe(true);
    });
    expect(entry().comments[0]).toMatchObject({ status: "answered", reply: "done" });
    await act(async () => {
      await review().discardPending(7);
    });
    expect(entry().comments).toHaveLength(2);
    await act(async () => {
      await review().discardPending();
    });
    expect(entry().comments.map((c) => c.status)).toEqual(["answered"]);
  });

  it("runs one write at a time: a second write while one runs is not sent", async () => {
    const mock = createMockApi();
    let finish: (() => void) | undefined;
    const real = mock.api.orchestrator.setReviewed.bind(mock.api.orchestrator);
    const calls: string[] = [];
    mock.api.orchestrator.setReviewed = (d, p, l, path, reviewed, pr) => {
      calls.push(path);
      return new Promise((resolve, reject) => {
        finish = () => real(d, p, l, path, reviewed, pr).then(resolve, reject);
      });
    };
    await open(mock);
    let first: Promise<boolean> | undefined;
    await act(async () => {
      first = review().setReviewed("src/app.ts", true);
    });
    expect(review().busy).toBe(true);
    let second: boolean | undefined;
    await act(async () => {
      second = await review().setReviewed("docs/guide.md", true);
    });
    expect(second).toBe(false);
    expect(calls).toEqual(["src/app.ts"]);
    await act(async () => {
      finish!();
      await first;
    });
    expect(review().busy).toBe(false);
    expect(entry().marks).toEqual([{ path: "src/app.ts", current: true }]);
  });

  it("drops the answer of a location the user has left", async () => {
    const mock = createMockApi();
    let answer: ((e: ReviewEntry) => void) | undefined;
    mock.api.orchestrator.getReview = (_d, _p, location) =>
      location === worktree.id ? new Promise((resolve) => (answer = resolve)) : Promise.resolve({ comments: [], sending: true, marks: [] });
    const { rerender } = await open(mock);
    await rerender(<Probe location={root} />);
    await act(async () => {});
    await act(async () => {
      answer!({ comments: [], sending: false, marks: [{ path: "stale.ts", current: true }] });
    });
    expect(entry()).toEqual({ comments: [], sending: true, marks: [] });
  });

  it("reads again after a write when Refresh was pressed while it ran", async () => {
    const mock = createMockApi();
    let finish: (() => void) | undefined;
    const real = mock.api.orchestrator.setReviewed.bind(mock.api.orchestrator);
    mock.api.orchestrator.setReviewed = (...args) => new Promise((resolve, reject) => (finish = () => void real(...args).then(resolve, reject)));
    const getReview = jest.spyOn(mock.api.orchestrator, "getReview");
    await open(mock);
    let first: Promise<boolean> | undefined;
    await act(async () => {
      first = review().setReviewed("src/app.ts", true);
    });
    await act(async () => review().refresh());
    expect(getReview).toHaveBeenCalledTimes(1);
    await act(async () => {
      finish!();
      await first;
    });
    await act(async () => {});
    expect(getReview).toHaveBeenCalledTimes(2);
  });

  it("forgets a running write when the location changes", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.sendReview = () => new Promise(() => {});
    const { rerender } = await open(mock);
    await act(async () => {
      void review().send();
    });
    expect(review().busy).toBe(true);
    await rerender(<Probe location={root} />);
    await act(async () => {});
    expect(review().busy).toBe(false);
    await act(async () => {
      expect(await review().setReviewed("notes.txt", true)).toBe(true);
    });
  });

  it("reads again while a send runs, until it is done", async () => {
    jest.useFakeTimers();
    try {
      const mock = createMockApi();
      const answers = [true, true, false];
      mock.api.orchestrator.getReview = async () => ({ comments: [], sending: answers.shift() ?? false, marks: [] });
      await open(mock);
      expect(entry().sending).toBe(true);
      await act(async () => jest.advanceTimersByTime(SENDING_POLL_MS));
      expect(answers).toHaveLength(1);
      await act(async () => jest.advanceTimersByTime(SENDING_POLL_MS));
      expect(entry().sending).toBe(false);
      await act(async () => jest.advanceTimersByTime(SENDING_POLL_MS * 3));
      expect(answers).toHaveLength(0);
    } finally {
      jest.useRealTimers();
    }
  });

  it("lets a slow read answer while a send runs, rather than replacing it each tick", async () => {
    jest.useFakeTimers();
    try {
      const mock = createMockApi();
      let calls = 0;
      mock.api.orchestrator.getReview = () => {
        calls++;
        const sending = calls === 1;
        return new Promise((resolve) => (sending ? resolve({ comments: [], sending, marks: [] }) : setTimeout(() => resolve({ comments: [], sending, marks: [] }), SENDING_POLL_MS * 1.5)));
      };
      await open(mock);
      expect(entry().sending).toBe(true);
      for (let i = 0; i < 4; i++) await act(async () => jest.advanceTimersByTime(SENDING_POLL_MS));
      expect(entry().sending).toBe(false);
    } finally {
      jest.useRealTimers();
    }
  });

  it("re-reads the entry on refresh", async () => {
    const mock = createMockApi();
    await open(mock);
    await act(async () => {
      await review().add("src/app.ts", line, "one");
    });
    mock.control.markReviewSent(worktree.id);
    await act(async () => {
      review().refresh();
    });
    expect(entry().comments.map((c) => c.status)).toEqual(["sent"]);
  });
});

describe("useReview on a pull request (#2061 M5f2)", () => {
  it("does not write a pull request comment without the head its line was read at, and says why", async () => {
    const mock = createMockApi();
    const editReview = jest.spyOn(mock.api.orchestrator, "editReview");
    await open(mock, worktree, 101);
    await act(async () => {
      expect(await review().add("src/app.ts", line, "x")).toBe(false);
    });
    expect(editReview).not.toHaveBeenCalled();
    expect(review().error).toBe("review.comment.noHead");
  });

  it("does not show a write's refusal once the source changed", async () => {
    const mock = createMockApi();
    let refuse: (() => void) | undefined;
    mock.api.orchestrator.setReviewed = () => new Promise((_, reject) => (refuse = () => reject(new ApiError("refused", "busy"))));
    const { rerender } = await open(mock);
    let written: Promise<boolean> | undefined;
    await act(async () => {
      written = review().setReviewed("src/app.ts", true);
    });
    await rerender(<Probe location={worktree} pr={101} />);
    expect(review().pr).toBe(101);
    await act(async () => {
      refuse!();
      await written;
    });
    expect(review().error).toBeUndefined();
  });
});
