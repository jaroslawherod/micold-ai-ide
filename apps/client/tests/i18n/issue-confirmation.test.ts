// #2816 FR-018: every text of the confirmation of an issue write is in both catalogs.
import en from "../../src/i18n/en.json";
import pl from "../../src/i18n/pl.json";

const KEYS: [key: string, names: string[]][] = [
  ["confirmation.createIssue", ["{requester}", "{repository}"]],
  ["confirmation.commentOnIssue", ["{requester}", "{repository}", "{number}"]],
  ["confirmation.issueNoText", []],
  ["confirmation.issueCovers", ["{repository}"]],
];

describe("texts of the confirmation of an issue write", () => {
  it.each(KEYS)("%s is worded in English and Polish", (key, names) => {
    const [english, polish] = ([en, pl] as Record<string, string>[]).map((c) => c[key]);
    expect(english).toMatch(/\w{3}/);
    expect(polish).toMatch(/\w{3}/);
    expect(polish).not.toBe(english);
    for (const name of names) for (const text of [english, polish]) expect(text).toContain(name);
  });
});
