// All sessions' packing (3069 FR-206): every card as tall as its content, the next one under the
// shortest column. An item across all columns (a group's header) starts under the tallest one, so the
// groups keep their order.

export interface MasonryItem {
  height: number;
  /** Across every column. */
  full?: boolean;
}

export interface Masonry {
  /** Where each item goes, in the given order. */
  spots: { column: number; top: number }[];
  height: number;
}

export function masonry(items: readonly MasonryItem[], columns: number, gap: number): Masonry {
  // Where the next item of each column starts.
  let next = Array<number>(columns).fill(0);
  const spots = items.map(({ height, full }) => {
    const top = full ? Math.max(...next) : Math.min(...next);
    const column = full ? 0 : next.indexOf(top);
    if (full) next = next.map(() => top + height + gap);
    else next[column] = top + height + gap;
    return { column, top };
  });
  return { spots, height: spots.length === 0 ? 0 : Math.max(...next) - gap };
}
