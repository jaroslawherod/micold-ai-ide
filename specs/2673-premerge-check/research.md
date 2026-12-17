# Research: premerge-check

No `NEEDS CLARIFICATION` remained in the Technical Context. Each decision below names what was
chosen, why, and what was rejected.

## R1. How the check and the guard share the decision

- **Decision**: move the guard's row loop into `vl_evaluate` in `verdict-lib.sh`, with the carry
  comment as an optional callback the guard passes.
- **Rationale**: FR-005 wants the decisions once. The loop is the only place where approval, head
  validity, reachability, ledger-only diff and replay identity combine; the leaf helpers
  (`vl_approved`, `vl_is_sha`, `vl_ledger_diff`, `vl_identity`) are already shared. A callback at
  the same point keeps the guard's refusal order, so its lines and codes stay byte-identical.
- **Rejected**: (a) the check calls `verdict-guard.sh` and parses its line: the guard posts the
  carry comment (FR-006 forbids it in the check) and its text does not separate C5 from C8 without
  string matching. (b) a `--dry-run` flag on the guard: the guard would grow the check's ledger
  validation and argument handling, and the side-effect boundary would sit in a flag. (c) posting
  the comment after the loop instead of a callback: changes which refusal wins when two rows fail.
  (d) a copy of the loop in the check: what US3 forbids.

## R2. Slug names and exit codes

- **Decision**: passing slugs exit 0; `usage` 2; failures 10 to 21 in the order of the Background
  table (contract). C1 is `gh-failed`, covering both a failing `gh` and a malformed answer.
- **Rationale**: 1 is bash's generic failure and 7 is the guard's refusal, so both stay unused to
  avoid confusing a crash with a verdict. The spec's edge case names `gh-failed` for an
  unauthenticated `gh`; a malformed head from `gh` is the same infra class and gets the same action.
- **Rejected**: a separate `pr-unreadable` for a malformed head: two slugs with the same action; a
  single non-zero code with the slug only on stdout: FR-002 wants distinct codes.

## R3. Which ledger the check evaluates

- **Decision**: the ledger `vl_find_ledger <branch>` picks (what the guard will read), compared by
  repository-relative path with the `<unit>` ledger; a difference is `ledger-mismatch`.
- **Rationale**: parity (SC-002) holds only when both read the same file. The `<unit>` argument is
  the unit's claim; the comparison catches the case the spec names.
- **Rejected**: evaluating the `<unit>` ledger directly: passes PRs the guard then refuses when the
  branch names another ledger. Comparing content: the unit's checkout may hold unpushed rows, which
  the guard also reads when it runs from the same clone.

## R4. Where the repair lives

- **Decision**: `scripts/autopilot/ledger-repair.sh` decides derivability and writes through two
  new `schema.py` subcommands (`set`, `link-pr`).
- **Rationale**: FR-001 keeps the check read-only, and FR-008's rules are exact enough to script;
  leaving them to the unit's judgment is how the refused sessions went wrong. `schema.py` already
  owns the YAML subset (`review-add`, `decision-add`, `escalation`), so no second writer appears.
- **Rejected**: `premerge-check.sh --repair`: one script with and without side effects; `sed` on
  the YAML: breaks on lists and quoting; the unit editing by hand: not deterministic.

## R5. "The unit's only open PR"

- **Decision**: `gh pr list --head <branch> --state open` returns exactly the PR, and no ledger
  entry in an active state (`open`, `in-review`, `ci`) names another PR.
- **Rationale**: the branch is the unit's; the ledger states come from `schemas/enums.yml#state`
  (clarification D1). Both must agree, so neither a stale ledger nor a second PR is guessed past.
- **Rejected**: the ledger alone (misses an unrecorded PR); `gh` alone (misses a recorded PR on
  another branch, as a plan unit's).

## R6. Log directory

- **Decision**: default `$(git rev-parse --show-toplevel)/.autopilot/logs`, `${TMPDIR:-/tmp}`
  outside a work tree, `AUTOPILOT_LOG_DIR` still wins.
- **Rationale**: `/.autopilot/` is already ignored; the worktree is the one location every unit
  may write (Principle III). The fallback keeps `wait-merge.sh` usable from a plain directory.
- **Rejected**: `$SCRATCHPAD` (session-scoped, gone after a resume in a new session).

## R7. Test fixtures

- **Decision**: move the guard suite's own `gh` stub, `new_repo`, `write_ledger` and `pr_json`
  into `scripts/tests/lib/verdict-fixtures.sh`, sourced by both suites.
- **Rationale**: the parity test needs the same fixtures; copying them is the duplication
  `mise run duplication` budgets. `scripts/tests/lib/autopilot-fixtures.sh` stays as is: the
  verdict suite already overrides its stub.
- **Rejected**: extending `autopilot-fixtures.sh`: its simpler `gh` stub serves other suites, which
  would inherit comment and merge behavior they do not want.

## R8. CLAUDE.md scope

- **Decision**: the candidate table of plan D6: 7 rules added in one section of at most 8 lines,
  the wait-log rule dropped because the script default now enforces it.
- **Rationale**: every `CLAUDE.md` line is re-read on every call (US4); a rule that a default or a
  skill enforces costs without changing behavior.
- **Rejected**: a line per candidate (12 lines, past SC-005); putting them in the skills only
  (sessions outside autopilot read `CLAUDE.md`, not the skills).
