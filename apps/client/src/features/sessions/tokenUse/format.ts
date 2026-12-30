// Numbers and names of the page Token use (#3141, contracts/ui.md): whole up to 999,999, then compact
// with one decimal, whose whole number stays the accessible name and tooltip.
import type { PartRow } from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";
import { PSEUDO_LOCALE } from "../../../i18n/catalog";
import type { Translator } from "../../../i18n/translator";

const WHOLE_UP_TO = 999_999;

export const formatLocale = (locale: string) => (locale === PSEUDO_LOCALE ? "en" : locale);

export function formatTokens(locale: string, n: number): { shown: string; whole: string } {
  const whole = new Intl.NumberFormat(formatLocale(locale)).format(n);
  if (Math.abs(n) <= WHOLE_UP_TO) return { shown: whole, whole };
  const compact = new Intl.NumberFormat(formatLocale(locale), { notation: "compact", minimumFractionDigits: 1, maximumFractionDigits: 1 });
  return { shown: compact.format(n), whole };
}

export const formatPercent = (locale: string, share: number) => new Intl.NumberFormat(formatLocale(locale), { style: "percent", maximumFractionDigits: 0 }).format(share);

export const shareOf = (part: number, total: number) => (total > 0 ? part / total : 0);

/** The message of a wire name (`ci_fixes`) under `tokenUse.<of>`, whose key is in camel case. */
export const wireMessage = (of: string, name: string) => `tokenUse.${of}.${name.replace(/_(\w)/g, (_, c: string) => c.toUpperCase())}` as MessageId;

export const partName = (t: Translator["t"], part: string) => t(wireMessage("part", part));

/** A coordinator's harness is its own, not a project's (US4.3). */
export const sourceName = (t: Translator["t"], source: string, coordinator = false) => t(coordinator && source === "harness" ? "tokenUse.source.harnessOwn" : wireMessage("source", source));

export const kindName = (t: Translator["t"], kind: string) => t(wireMessage("kind", kind));

/** A row of the table of parts: a part, the CI fixes of all rounds, or one round under them. */
export interface PartLine {
  key: string;
  part: string;
  round: number | null;
  turns: number;
  total: number;
  weighted: number;
  models: PartRow["models"];
}

const line = (p: PartRow): PartLine => ({
  key: p.round ? `${p.part}-${p.round}` : p.part,
  part: p.part,
  round: p.round ?? null,
  turns: p.turns,
  total: p.figures.total,
  weighted: p.figures.weighted,
  models: p.models,
});

/** The parts that have tokens, largest first, the CI fixes of several rounds as one part with a row each. */
export function partLines(parts: readonly PartRow[]): PartLine[] {
  const groups = new Map<string, PartLine[]>();
  for (const p of parts) if (p.figures.total > 0) groups.set(p.part, [...(groups.get(p.part) ?? []), line(p)]);
  const made = [...groups.values()].map((rows) => {
    if (rows.length === 1 && rows[0]!.round === null) return { total: rows[0]!.total, lines: rows };
    const rounds = [...rows].sort((a, b) => (a.round ?? 0) - (b.round ?? 0));
    const sum = (of: (r: PartLine) => number) => rows.reduce((n, r) => n + of(r), 0);
    const all: PartLine = { key: rows[0]!.part, part: rows[0]!.part, round: null, turns: sum((r) => r.turns), total: sum((r) => r.total), weighted: sum((r) => r.weighted), models: [] };
    return { total: all.total, lines: [all, ...rounds] };
  });
  return made.sort((a, b) => b.total - a.total).flatMap((g) => g.lines);
}
