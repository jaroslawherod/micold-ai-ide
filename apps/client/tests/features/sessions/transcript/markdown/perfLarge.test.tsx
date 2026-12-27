// 2377 T042 (SC-005, research R7, spec edge case "a very large message"): a chunk appended to a
// 100 KB message costs at most 1.2 x what the legacy renderer costs for the same append, and does
// not hold the page for a noticeable time. 100 KB keeps both renderers within a 768 MB test heap;
// first mount of larger messages is a follow-up (D13).
import { compareUpdates, RATIO } from "../../../../support/updateCost";

// A 100 KB message mounted twice, 12 appends.
jest.setTimeout(120_000);

/** An append that takes longer than this would be a visible stall of the page. */
const NOTICEABLE_MS = 1_000;

const CHUNK =
  "# Title\n\nSome **bold** text with `code` and [a link](https://e.x).\n\n- item\n  - sub\n\n> quote\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```ts\nconst a = 1;\n```\n\n";
const LARGE = CHUNK.repeat(Math.ceil(100_000 / CHUNK.length));

it("appends a chunk to a 100 KB message within 1.2 x the legacy renderer (SC-005, a very large message)", async () => {
  const append = (texts: readonly string[], run: number) => [`${texts[0]} word${run}`];
  const { fresh, ratio } = await compareUpdates("append to 100 KB", [LARGE], append);
  expect(ratio).toBeLessThanOrEqual(RATIO);
  expect(fresh).toBeLessThan(NOTICEABLE_MS);
});
