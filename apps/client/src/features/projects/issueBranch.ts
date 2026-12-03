// The branch a worktree made from a GitHub issue (#2061 M4c2) or a Jira ticket (M4c3b) gets: the desktop's issue naming
// (crates/micold-core/src/naming.rs `naming_for_issue` and `derive`), so a worktree made here reads
// the same as one made there and the daemon finds its issue number again: `{type}/{number}_{name}`.
import type { IssueRow, LabelType, TicketRow } from "@micold/protocol";

/** The ticket boundary (`naming::TICKET_SEP`). */
const TICKET_SEP = "_";
/** The longest name an issue title is cut to (`naming::ISSUE_NAME_SLUG_MAX`). */
const NAME_MAX = 50;
/** The daemon's default label → type mapping (`issue_types::default_mapping`), first match wins: used only until (or unless) the daemon's own mapping is read. */
export const DEFAULT_LABEL_TYPES: readonly LabelType[] = [
  { label: "bug", type: "fix" },
  { label: "enhancement", type: "feat" },
  { label: "documentation", type: "docs" },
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

/** The type of the first mapped label, ignoring case; `mapping` is the daemon's own (#2061 M5d). */
export function typeForLabels(labels: readonly string[], mapping: readonly LabelType[] = DEFAULT_LABEL_TYPES): string {
  const lower = labels.map((l) => l.trim().toLowerCase());
  return mapping.find((e) => lower.includes(e.label.trim().toLowerCase()))?.type ?? DEFAULT_TYPE;
}

/** `naming::derive` with a ticket: `{type}/{slug(ticket)}_{name}`, typed by `typed` (`type_for_issue`). */
function derive(ticket: string, title: string, typed: readonly string[], mapping: readonly LabelType[]): string {
  const name = slugify(nameFromTitle(title)) || "issue";
  return `${typeForLabels(typed, mapping)}/${slugify(ticket)}${TICKET_SEP}${name}`;
}

/** The new branch for `issue`, e.g. `fix/42_login-crashes-on-an-empty-password`. */
export function issueBranch(issue: Pick<IssueRow, "number" | "title" | "labels">, mapping: readonly LabelType[] = DEFAULT_LABEL_TYPES): string {
  return derive(String(issue.number), issue.title, issue.labels, mapping);
}

/** The new branch for a Jira ticket, e.g. `fix/abc-7_login-fails`: its key is the ticket, and its issue type is matched before its labels. */
export function ticketBranch(ticket: Pick<TicketRow, "key" | "title" | "labels" | "typeName">, mapping: readonly LabelType[] = DEFAULT_LABEL_TYPES): string {
  return derive(ticket.key, ticket.title, ticket.typeName ? [ticket.typeName, ...ticket.labels] : ticket.labels, mapping);
}
