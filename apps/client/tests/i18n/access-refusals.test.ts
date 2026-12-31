// #2816 FR-018, #3060 FR-023: every text of a start refused for the project's access or its flow is in both catalogs, and
// each reason a token is unusable, or the flow could not be read, has its own.
import type { FlowUnread, TokenReason } from "@micold/protocol";
import { FLOW_UNREAD_KEY, TOKEN_REASON_KEY } from "../../src/features/coordination/board";
import en from "../../src/i18n/en.json";
import pl from "../../src/i18n/pl.json";

const REASONS: Record<TokenReason, true> = { none: true, unsaved: true, ambiguous: true, rejected: true, cannot_push: true };
const KEYS = [...new Set([...Object.values(TOKEN_REASON_KEY), "board.refusal.title", "board.refusal.author", "board.refusal.settings", "board.refusal.authorDocs", ...Object.values(FLOW_UNREAD_KEY), ...Object.keys(en).filter((key) => key.startsWith("board.flowRefusal."))])];
const UNREAD: Record<FlowUnread, true> = { not_on_github: true, no_answer: true, refused: true, not_found: true, labels_unread: true, check_failed: true, still_being_read: true };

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

  it("has a text of its own for each thing that kept a flow from being read", () => {
    expect(Object.keys(FLOW_UNREAD_KEY).sort()).toEqual(Object.keys(UNREAD).sort());
    const texts = Object.values(FLOW_UNREAD_KEY).map((key) => en[key]);
    expect(new Set(texts).size).toBe(texts.length);
  });
});
