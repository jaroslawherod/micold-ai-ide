// 3069 T002: the bar's one state (FR-023) and what gives way when room runs out (FR-011).
import { barState } from "../../../../src/features/platform/shell/barState";
import { barFit, TITLE_MIN, type BarWidths } from "../../../../src/features/platform/shell/barFit";

const state = (label: string) => ({ glyph: "●", tone: "muted" as const, label });

describe("barState", () => {
  it.each([
    ["a shown conversation", { screen: { state: state("running") }, session: { state: state("idle") }, run: { state: state("Needs your answer") } }, "Needs your answer"],
    ["a coordinator that is not running", { screen: { state: state("failed"), overridesRun: true }, run: { state: state("Ended") } }, "failed"],
    ["a terminal session", { session: { state: state("working") } }, "working"],
    ["no conversation shown", { screen: { state: state("running") } }, "running"],
    ["a worker under a stopped coordinator", { screen: {}, session: { state: state("working") }, run: { state: state("Running") } }, "Running"],
  ])("%s", (_name, parts, label) => {
    expect(barState(parts)?.label).toBe(label);
  });
});

const W: BarWidths = { fixed: 200, title: 200, productName: 60, figures: 120, globals: 96, lead: 150, needsWord: 50, views: 400 };
const all = 200 + 200 + 60 + 120 + 96 + 150 + 400;

describe("barFit", () => {
  const kept = (available: number) => barFit(available, W);
  it("drops nothing where all fits", () => {
    expect(kept(all)).toEqual({ productName: true, figures: true, globals: true, lead: true, needsWord: true, viewsCollapsed: false });
  });
  it("gives up in order: product name, figures, globals, path lead, the name's room, then the needs-you word, then the views", () => {
    expect(kept(all - 1)).toMatchObject({ productName: false, figures: true });
    expect(kept(all - 61)).toMatchObject({ figures: false, globals: true });
    expect(kept(all - 181)).toMatchObject({ globals: false, lead: true });
    expect(kept(all - 277)).toMatchObject({ lead: false, needsWord: true, viewsCollapsed: false });
    const cut = 200 + TITLE_MIN + 400;
    expect(kept(cut)).toMatchObject({ needsWord: true, viewsCollapsed: false });
    expect(kept(cut - 1)).toMatchObject({ needsWord: false, viewsCollapsed: false });
    expect(kept(cut - 51)).toMatchObject({ viewsCollapsed: true });
  });
  it.each([
    // [what, widths, dropped path lead at all - 229, where dropping Settings and account frees enough only if it frees both]
    ["Settings and account move into a menu that is there", {}, false],
    ["Settings and account bring the overflow button with them", { globalsKeep: 48 }, true],
  ])("counts only what a drop frees: %s", (_what, extra, leadGone) => {
    const fit = barFit(all - 229, { ...W, ...extra });
    expect({ globals: fit.globals, leadGone: !fit.lead }).toEqual({ globals: false, leadGone });
  });
  it("counts the details button a dropped path lead brings", () => {
    expect(barFit(all - 277, W).viewsCollapsed).toBe(false);
    const cut = 200 + TITLE_MIN + 400;
    expect(barFit(cut, { ...W, leadKeep: 48 }).needsWord).toBe(false);
  });
  it("never collapses views that are not there", () => {
    expect(barFit(10, { ...W, views: 0 }).viewsCollapsed).toBe(false);
  });
});
