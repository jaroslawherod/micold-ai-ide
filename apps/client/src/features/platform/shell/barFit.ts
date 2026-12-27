// What the top bar gives up when it lacks room (3069 FR-011), decided from measured widths only: fonts
// differ between machines. Pure.

/** The least a cut name keeps. */
export const TITLE_MIN = 96;

export interface BarWidths {
  /** Everything that is never given up, gaps included. */
  fixed: number;
  /** The name, uncut. */
  title: number;
  productName: number;
  figures: number;
  /** Settings and account as buttons. */
  globals: number;
  /** The leading parts of the path. */
  lead: number;
  /** The filters as chips; 0 without filters. */
  filters: number;
}

export interface BarFit {
  productName: boolean;
  figures: boolean;
  globals: boolean;
  lead: boolean;
  filtersCollapsed: boolean;
}

export function barFit(available: number, w: BarWidths): BarFit {
  const fit: BarFit = { productName: true, figures: true, globals: true, lead: true, filtersCollapsed: false };
  let need = w.fixed + w.title + w.productName + w.figures + w.globals + w.lead + w.filters;
  for (const piece of ["productName", "figures", "globals", "lead"] as const) {
    if (need <= available) return fit;
    fit[piece] = false;
    need -= w[piece];
  }
  // The name is cut by the layout; the filters collapse only when even a cut name leaves no room.
  fit.filtersCollapsed = w.filters > 0 && need - w.title + Math.min(w.title, TITLE_MIN) > available;
  return fit;
}
