// #2126 T018 (US6, FR-018): the orchestrator's own GitHub reads refuse a project with no token,
// with an ambiguous owner match, or whose token GitHub refuses. Each has its own text in every
// shipped locale, never the generic refusal and never the `gh` texts of the daemon's own reads.
import { ApiError } from "@micold/protocol";
import en from "../../src/i18n/en.json";
import pl from "../../src/i18n/pl.json";
import { errorKeyOf, refusalMessage } from "../../src/features/session/errors";

const TOKEN_REFUSALS = ["no_github_token", "github_token_ambiguous", "token_refused"];

describe("GitHub token refusals", () => {
  it.each(TOKEN_REFUSALS)("%s has its own key", (reason) => {
    const key = refusalMessage(reason);
    expect(key).not.toBe("refusal.unknown");
    expect(errorKeyOf(new ApiError("refused", reason))).toBe(key);
  });

  it.each(TOKEN_REFUSALS)("%s is worded in English and Polish, naming a token, not gh", (reason) => {
    const key = refusalMessage(reason);
    for (const catalog of [en, pl] as Record<string, string>[]) {
      const text = catalog[key];
      expect(text).toBeDefined();
      expect(text!.toLowerCase()).toContain("token");
      expect(text).not.toContain("gh");
    }
  });

  it("tells no token and an ambiguous match apart", () => {
    expect(refusalMessage("no_github_token")).not.toBe(refusalMessage("github_token_ambiguous"));
  });
});
