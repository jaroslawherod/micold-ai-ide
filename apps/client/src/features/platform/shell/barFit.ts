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
  /** What stands in the bar for Settings and account once dropped: an overflow button that was not there. */
  globalsKeep?: number;
  /** The same for the path: a details button that was not there. */
  leadKeep?: number;
  /** The word beside the needs-you count; 0 without one. */
  needsWord: number;
  /** The views or filters side by side; 0 without them. */
  views: number;
}

export interface BarFit {
  productName: boolean;
  figures: boolean;
  globals: boolean;
  lead: boolean;
  needsWord: boolean;
  viewsCollapsed: boolean;
}

export function barFit(available: number, w: BarWidths): BarFit {
  const fit: BarFit = { productName: true, figures: true, globals: true, lead: true, needsWord: true, viewsCollapsed: false };
  let need = w.fixed + w.title + w.productName + w.figures + w.globals + w.lead + w.views;
  for (const piece of ["productName", "figures", "globals", "lead"] as const) {
    if (need <= available) return fit;
    fit[piece] = false;
    need -= w[piece];
    if (piece === "globals") need += w.globalsKeep ?? 0;
    if (piece === "lead") need += w.leadKeep ?? 0;
  }
  // The name is cut by the layout. Only when even a cut name leaves no room does the needs-you word go
  // (its count stays), and then the views or filters become one control.
  const cut = () => need - w.title + Math.min(w.title, TITLE_MIN) > available;
  if (!cut()) return fit;
  fit.needsWord = false;
  need -= w.needsWord;
  fit.viewsCollapsed = w.views > 0 && cut();
  return fit;
}
