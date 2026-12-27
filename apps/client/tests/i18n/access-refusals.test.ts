// #2816 FR-018: every text of a start refused for the project's access is in both catalogs, and each
// reason a token is unusable has its own.
import type { TokenReason } from "@micold/protocol";
import { TOKEN_REASON_KEY } from "../../src/features/coordination/board";
import en from "../../src/i18n/en.json";
import pl from "../../src/i18n/pl.json";

const REASONS: Record<TokenReason, true> = { none: true, unsaved: true, ambiguous: true, rejected: true, cannot_push: true };
const KEYS = [...Object.values(TOKEN_REASON_KEY), "board.refusal.title", "board.refusal.author", "board.refusal.settings", "board.refusal.authorDocs"];

describe("texts of a refused start", () => {
  it.each(KEYS)("%s is worded in English and Polish", (key) => {
    const [english, polish] = ([en, pl] as Record<string, string>[]).map((c) => c[key]);
    expect(english).toMatch(/\w{3}/);
    expect(polish).toMatch(/\w{3}/);
    expect(polish).not.toBe(english);
  });

  it("has a text of its own for each reason, naming the repository", () => {
    expect(Object.keys(TOKEN_REASON_KEY).sort()).toEqual(Object.keys(REASONS).sort());
    const texts = Object.values(TOKEN_REASON_KEY).map((key) => en[key]);
    expect(new Set(texts).size).toBe(texts.length);
    for (const text of texts) expect(text).toContain("{repository}");
  });
});
