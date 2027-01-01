#!/usr/bin/env bash
# Mutation-test the lines a change touched (#1931): `cargo mutants --in-diff` over the diff against
# <base>, limited to the Rust globs of scripts/ci/guardrails-scope.conf, with each mutant checked by
# the tests of its own crate, run by nextest.
#
#   scripts/ci/mutants-diff.sh [base-ref=origin/main] [out-dir=mutants-diff-out]
#
# --copy-vcs true keeps .git in cargo-mutants' scratch copy: tests that run git (micold-core's
# documentation_is_not_read, via git check-attr) fail the unmutated baseline (exit 4) without it.
#
# Dependencies are built at opt-level 2, for this run only (#3424): the orchestrator's tests are
# CPU-bound, mostly in them, and unoptimised they alone took 21 to 25 minutes of CI's 40-minute
# budget, once for the baseline and again for each mutant. "*" leaves the workspace's crates, the
# ones mutated, as Cargo.toml has them.
#
# MUTANTS_SHARD=k/n runs only shard k of n of the mutants (cargo-mutants --shard), so CI can split
# them across jobs; each shard still builds and tests the unmutated baseline once.
#
# MUTANTS_BUDGET=<seconds> stops cargo-mutants after that long. CI sets it below the job's own time
# limit, which cancels the job and loses every result: a day of main has more mutants than fit. The
# run is then partial: the summary says how many were tested, a warning is raised, and the exit code
# speaks for those only. With none tested it stays non-zero.
#
# MUTANTS_ADVISORY=true exits 0 for missed or timed-out mutants (2, 3); they are still reported. CI
# sets it for the nightly, whose survivors go to the tracking issue (#3052).
#
# Writes <out-dir>/missed.txt and timeout.txt (mutants the tests did not catch) and a markdown
# report to <out-dir>/summary.md, which is also appended to $GITHUB_STEP_SUMMARY when that is set.
# Exit 0 when every mutant was caught or none applies; otherwise cargo-mutants' own code (2 missed,
# 3 timeout, 4 the unmutated tree already fails). CI treats the job as advisory: see
# docs/development/diff-guardrails.md. Run it through `mise run mutants-diff` for the build lock.

set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT" || exit 2
base="${1:-origin/main}"
out="${2:-mutants-diff-out}"
mkdir -p "$out"

mapfile -t globs < <(python3 scripts/ci/diff-coverage.py --print-globs rust)
[ "${#globs[@]}" -gt 0 ] || { echo "mutants-diff: no [rust] globs in scripts/ci/guardrails-scope.conf" >&2; exit 2; }
git diff --no-color "$(git merge-base "$base" HEAD)" HEAD >"$out/pr.diff" || exit 2

args=(mutants --in-diff "$out/pr.diff" --test-tool nextest --copy-vcs true --output "$out/raw")
args+=(--cargo-arg='--config=profile.dev.package."*".opt-level=2')
for g in "${globs[@]}"; do args+=(--file "$g"); done
[ -z "${MUTANTS_SHARD:-}" ] || args+=(--shard "$MUTANTS_SHARD")
run=(cargo "${args[@]}")
[ -z "${MUTANTS_BUDGET:-}" ] || run=(timeout --signal=INT --kill-after=60 "$MUTANTS_BUDGET" "${run[@]}")
started=$SECONDS
"${run[@]}"
rc=$?
elapsed=$((SECONDS - started))

found="$out/raw/mutants.out"
for f in missed timeout; do
  if [ -f "$found/$f.txt" ]; then cp "$found/$f.txt" "$out/$f.txt"; else : >"$out/$f.txt"; fi
done
# 124: `timeout` ended the run; 137: it had to kill it, which a kill from elsewhere (the OOM
# killer) also gives, so 137 is the budget only once the budget is used up.
partial=
if [ -n "${MUTANTS_BUDGET:-}" ] && { [ "$rc" = 124 ] || { [ "$rc" = 137 ] && [ "$elapsed" -ge "$MUTANTS_BUDGET" ]; }; }; then
  tested="$(cat "$found"/{caught,missed,timeout,unviable}.txt 2>/dev/null | wc -l)"
  total="$(python3 -c 'import json,sys; print(len(json.load(open(sys.argv[1]))))' "$found/mutants.json" 2>/dev/null || echo "an unknown number")"
  partial="Stopped at the time budget of ${MUTANTS_BUDGET} s: $tested of $total mutants tested."
  echo "::warning title=mutants on the diff::$partial"
  # With nothing tested (the baseline alone used the budget up) there is no result: keep the code.
  if [ -s "$out/missed.txt" ]; then rc=2; elif [ -s "$out/timeout.txt" ]; then rc=3; elif [ "$tested" -gt 0 ]; then rc=0; fi
fi
{
  echo "### mutants on the diff (advisory)"
  echo
  [ -z "$partial" ] || { echo "$partial"; echo; }
  case "$rc" in
    0) echo "No missed mutants${partial:+ among those tested}." ;;
    2|3) echo "Mutants the tests did not catch: $(wc -l <"$out/missed.txt") missed, $(wc -l <"$out/timeout.txt") timed out."
       echo
       echo '```'
       cat "$out/missed.txt" "$out/timeout.txt"
       echo '```' ;;
    *) echo "cargo-mutants stopped with exit code $rc before finishing." ;;
  esac
} | tee "$out/summary.md" >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
rm -rf "$out/raw" "$out/pr.diff"
if [ "${MUTANTS_ADVISORY:-}" = true ] && { [ "$rc" = 2 ] || [ "$rc" = 3 ]; }; then rc=0; fi
exit "$rc"
