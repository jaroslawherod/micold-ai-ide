// #2198 FR-007: each refusal reason of a terminal stream is worded on its own, in both languages; an
// unknown one gets the generic refusal, never the server's message.
import en from "../../src/i18n/en.json";
import pl from "../../src/i18n/pl.json";
import { REFUSAL_REASONS, refusalMessage, streamRefusalMessage } from "../../src/features/session/errors";

describe("refusalMessage", () => {
  it("words every reason with a message of its own, present in en and pl", () => {
    const keys = REFUSAL_REASONS.map((r) => refusalMessage(r));
    expect(keys).not.toContain("refusal.unknown");
    expect(new Set(keys).size).toBe(keys.length);
    for (const key of keys) {
      expect(en).toHaveProperty([key]);
      expect(pl).toHaveProperty([key]);
    }
  });

  it("gives an unknown reason the generic refusal", () => {
    expect(refusalMessage("something_new")).toBe("refusal.unknown");
    expect(refusalMessage("toString")).toBe("refusal.unknown");
    expect(streamRefusalMessage("refused", "something_new")).toBe("refusal.unknown");
  });

  it("words a stream refusal by its daemon reason when it has one, else by its code", () => {
    expect(streamRefusalMessage("refused", "not_found")).toBe("refusal.notFound");
    expect(streamRefusalMessage("unavailable")).toBe("error.unavailable");
  });
});
