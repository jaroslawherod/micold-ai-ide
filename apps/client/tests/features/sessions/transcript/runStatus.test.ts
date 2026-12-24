// 2296 T013 (FR-004): the pill's status; disconnected beats needs-answer beats ended beats running.
import { runStatus } from "../../../../src/features/sessions/transcript/runStatus";

const base = { connected: true, connection: "live", pendingPrompts: 0, working: true } as const;

describe("runStatus", () => {
  it("is running when live with nothing pending and a turn in progress", () => expect(runStatus(base)).toBe("running"));
  it("is idle when live with nothing pending and no turn in progress (BUG-2514)", () => expect(runStatus({ ...base, working: false })).toBe("idle"));
  it("is ended once the transcript closed", () => expect(runStatus({ ...base, connection: "closed" })).toBe("ended"));
  it("needs an answer while a prompt is held, even when closed", () => {
    expect(runStatus({ ...base, pendingPrompts: 1 })).toBe("needsAnswer");
    expect(runStatus({ ...base, connection: "closed", pendingPrompts: 1 })).toBe("needsAnswer");
  });
  it("is disconnected when the API or the stream dropped, before everything else", () => {
    expect(runStatus({ ...base, connected: false, pendingPrompts: 2 })).toBe("disconnected");
    expect(runStatus({ ...base, connection: "disconnected", pendingPrompts: 2 })).toBe("disconnected");
    expect(runStatus({ ...base, connection: "refused" })).toBe("disconnected");
  });
  it("keeps disconnected, needs-answer and ended over idle (BUG-2514)", () => {
    const idle = { ...base, working: false };
    expect(runStatus({ ...idle, connected: false })).toBe("disconnected");
    expect(runStatus({ ...idle, pendingPrompts: 1 })).toBe("needsAnswer");
    expect(runStatus({ ...idle, connection: "closed" })).toBe("ended");
  });
});
