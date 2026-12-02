// The branch a worktree made from a GitHub issue gets (#2061 M4c2): the desktop's issue naming
// (crates/micold-core/src/naming.rs `naming_for_issue` and `derive`), so a worktree made here reads
// the same as one made there and the daemon finds its issue number again: `{type}/{number}_{name}`.
import type { IssueRow } from "@micold/protocol";

/** The ticket boundary (`naming::TICKET_SEP`). */
const TICKET_SEP = "_";
/** The longest name an issue title is cut to (`naming::ISSUE_NAME_SLUG_MAX`). */
const NAME_MAX = 50;
/** The daemon's default label → type mapping (`issue_types::default_mapping`), first match wins. */
const LABEL_TYPES: readonly (readonly [string, string])[] = [
  ["bug", "fix"],
  ["enhancement", "feat"],
  ["documentation", "docs"],
];
/** The type when no label maps: the desktop asks; here a new feature is the likeliest. */
const DEFAULT_TYPE = "feat";
const WINDOWS_RESERVED = new Set(["con", "prn", "aux", "nul", ...[1, 2, 3, 4, 5, 6, 7, 8, 9].flatMap((n) => [`com${n}`, `lpt${n}`])]);

/** `naming::slugify`: ASCII letters and digits, lower case, every other run one `-`, none at the ends. */
export function slugify(raw: string): string {
  // ASCII first, as the daemon does: a letter that only lower-cases to ASCII (`K`, Kelvin) is dropped.
  const out = raw
    .replace(/[^A-Za-z0-9]+/g, "-")
    .toLowerCase()
    .replace(/^-+|-+$/g, "");
  return WINDOWS_RESERVED.has(out) ? `${out}-wt` : out;
}

/** `naming::name_from_title`: the longest run of leading words whose slug fits, else the slug cut. */
export function nameFromTitle(title: string): string {
  const words = title.split(/\s+/).filter(Boolean);
  const whole = words.join(" ");
  if (!slugify(whole)) return "";
  const fits = (c: string) => slugify(c).length <= NAME_MAX;
  if (fits(whole)) return whole;
  for (let n = words.length - 1; n >= 1; n--) {
    const candidate = words.slice(0, n).join(" ");
    if (fits(candidate) && slugify(candidate)) return candidate;
  }
  return slugify(whole).slice(0, NAME_MAX).replace(/-+$/, "");
}

/** The type of the first mapped label, ignoring case. */
export function typeForLabels(labels: readonly string[]): string {
  const lower = labels.map((l) => l.trim().toLowerCase());
  return LABEL_TYPES.find(([label]) => lower.includes(label))?.[1] ?? DEFAULT_TYPE;
}

/** The new branch for `issue`, e.g. `fix/42_login-crashes-on-an-empty-password`. */
export function issueBranch(issue: Pick<IssueRow, "number" | "title" | "labels">): string {
  const name = slugify(nameFromTitle(issue.title)) || "issue";
  return `${typeForLabels(issue.labels)}/${issue.number}${TICKET_SEP}${name}`;
}
