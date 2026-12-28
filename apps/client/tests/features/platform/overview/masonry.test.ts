// 3069 US7 (FR-206): each card as tall as its content, the next one under the shortest column, and a
// group's header across all of them, so that the groups keep their order.
import { masonry } from "../../../../src/features/platform/overview/masonry";

const cards = (...heights: number[]) => heights.map((height) => ({ height }));
const header = { height: 20, full: true };

describe("masonry", () => {
  it.each([
    ["nothing", [], 3, { spots: [], height: 0 }],
    ["one column stacks with the gap", cards(50, 30), 1, { spots: [{ column: 0, top: 0 }, { column: 0, top: 60 }], height: 90 }],
    ["the first row fills from the start", cards(50, 30, 40), 3, { spots: [{ column: 0, top: 0 }, { column: 1, top: 0 }, { column: 2, top: 0 }], height: 50 }],
    [
      "the next card goes under the shortest column, not a row below the tallest",
      cards(100, 30, 40, 20),
      2,
      { spots: [{ column: 0, top: 0 }, { column: 1, top: 0 }, { column: 1, top: 40 }, { column: 1, top: 90 }], height: 110 },
    ],
    [
      "a header starts under every column, and the cards after it under it",
      [header, ...cards(100, 30), header, ...cards(10)],
      2,
      { spots: [{ column: 0, top: 0 }, { column: 0, top: 30 }, { column: 1, top: 30 }, { column: 0, top: 140 }, { column: 0, top: 170 }], height: 180 },
    ],
  ])("%s", (_name, items, columns, expected) => {
    expect(masonry(items, columns, 10)).toEqual(expected);
  });
});
