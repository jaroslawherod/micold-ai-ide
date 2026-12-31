#!/usr/bin/env bash
# Classify the failed jobs of a red PR's latest CI run (#2716).
#
#   scripts/ci/ci-triage.sh <pr>
#
# Prints one JSON document (under 4 KB) on stdout:
#   {"pr":N,"run":ID,"overall":"NONE|INFRA|KNOWN_FLAKE|CODE",
#    "jobs":[{"id":JOB,"name":"...","class":"INFRA|KNOWN_FLAKE|CODE","evidence":"line"[,"flake":"id","issue":"link"]}]}
# Every failed job (failure or timed out) is classified except the gate (`ci complete`; on a draft
# `draft checks`, #2849); cancelled and skipped jobs are not. The overall class is the worst: CODE > KNOWN_FLAKE > INFRA > NONE.
#
# Per job log, first match wins:
#   1. a ci/flakes.yaml signature            -> KNOWN_FLAKE (names the entry id and its issue)
#   2. `FAIL [`, `panicked at`, a compile error -> CODE (also when an INFRA line is present)
#   3. an infrastructure line (registry rate limit, runner shutdown, ...) -> INFRA
#   4. nothing, or an empty log              -> CODE
# The log is `gh run view --log-failed --job`; when that is empty, the jobs API log
# (`gh api repos/<repo>/actions/jobs/<id>/logs`).
#
# Exit: 0 no CODE job, 1 any CODE job, 2 the run is unreadable or ci/flakes.yaml is invalid.
#
#   scripts/ci/ci-triage.sh --accuracy <fixture>      (#2717, offline)
#
# Classifies the excerpt of every hand-labeled job in <fixture> (scripts/tests/fixtures/ci-triage/
# labeled-runs.yaml) with the same rules and prints runs, total, correct, accuracy and the confusion
# per label, then each miss. A KNOWN_FLAKE label names its ci/flakes.yaml entry in `flake`, and is
# correct only when that entry matched. Exit: 0 accuracy >= 90% and no CODE job classified
# otherwise, 1 when either fails, 2 when the fixture or ci/flakes.yaml is invalid.
#
# Env: REPO (default: the current repo), CI_FLAKES (default ci/flakes.yaml next to this script's repo),
#      CI_WORKFLOW_FILE (default ci.yml).
# Tested by scripts/tests/ci-triage.test.sh.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
flakes_file="${CI_FLAKES:-$here/../../ci/flakes.yaml}"
workflow="${CI_WORKFLOW_FILE:-ci.yml}"
max_evidence=160
max_jobs=12

die() { echo "ci-triage: $*" >&2; exit 2; }
pr="${1:-}" fixture=""
if [ "$pr" = --accuracy ]; then
  fixture="${2:-}"
  [ -f "$fixture" ] || die "usage: ci-triage.sh --accuracy <fixture>"
else
  [[ "$pr" =~ ^[0-9]+$ ]] || die "usage: ci-triage.sh <pr-number> | --accuracy <fixture>"
fi

# Flake entries as TSV (id, issue, signature); a bad entry is an error, never a silent skip.
flakes_tsv="$(awk '
  function flush() {
    if (!open) return
    if (id == "" || issue == "" || sig == "") {
      printf "entry %s is missing %s\n", (id == "" ? "(no id)" : id), (id == "" ? "id" : issue == "" ? "an issue link" : "a signature") > "/dev/stderr"
      bad = 1
    } else if (issue !~ /^#[0-9]+$/ && issue !~ /^https?:\/\/[^ ]*\/issues\/[0-9]+$/) {
      printf "entry %s: issue %s is not a link\n", id, issue > "/dev/stderr"; bad = 1
    } else printf "%s\t%s\t%s\n", id, issue, sig
    open = 0; id = ""; issue = ""; sig = ""
  }
  function val(s) { sub(/^[^:]*:[ ]*/, "", s); sub(/[ ]+#[^'"'"'"]*$/, "", s)
    if (s ~ /^".*"$/ || s ~ /^'"'"'.*'"'"'$/) s = substr(s, 2, length(s) - 2); return s }
  /^[ ]*#/ || /^[ ]*$/ { next }
  /^flakes:/ { next }
  /^[ ]*-[ ]/ { flush(); open = 1; sub(/^[ ]*-[ ]*/, ""); line = $0
    if (line ~ /^id:/) id = val(line); else if (line ~ /^issue:/) issue = val(line); else if (line ~ /^signature:/) sig = val(line); next }
  /^[ ]+id:/ { id = val($0); next }
  /^[ ]+issue:/ { issue = val($0); next }
  /^[ ]+signature:/ { sig = val($0); next }
  END { flush(); exit bad }
' "$flakes_file")" || die "invalid $flakes_file"

while IFS=$'\t' read -r fid _ fsig; do
  [ -n "$fid" ] || continue
  grep -E -e "$fsig" </dev/null >/dev/null 2>&1
  [ "$?" -ne 2 ] || die "invalid $flakes_file: entry $fid has a signature that is not an extended regex"
done <<<"$flakes_tsv"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
code_re='FAIL \[|panicked at|error\[E[0-9]+\]|error: could not compile|^error: aborting due to'
infra_re='429 Too Many Requests|toomanyrequests|received a shutdown signal|TLS handshake timeout|connection reset by peer.*(registry|docker)|No space left on device|E: Failed to fetch https?://'

clean() { sed -E 's/\x1b\[[0-9;]*m//g; s/^[0-9T:.Z-]+ //' | cut -c1-"$max_evidence"; }

class=""; evidence=""; flake=""; issue=""
classify() { # <log file>: sets class, evidence, flake, issue
  local f="$1" id is sig line
  class=""; evidence=""; flake=""; issue=""
  while IFS=$'\t' read -r id is sig; do
    [ -n "$id" ] || continue
    if line="$(grep -m1 -E -e "$sig" "$f" 2>/dev/null)"; then
      class=KNOWN_FLAKE; evidence="$(clean <<<"$line")"; flake="$id"; issue="$is"; return
    fi
  done <<<"$flakes_tsv"
  if line="$(grep -m1 -E -e "$code_re" "$f" 2>/dev/null)"; then class=CODE; evidence="$(clean <<<"$line")"; return; fi
  if line="$(grep -m1 -E -e "$infra_re" "$f" 2>/dev/null)"; then class=INFRA; evidence="$(clean <<<"$line")"; return; fi
  class=CODE
  if [ -s "$f" ]; then evidence="no INFRA or KNOWN_FLAKE signature matched"; else evidence="empty job log"; fi
}

# --accuracy: every labeled job's excerpt through classify, against its label. No network.
accuracy() {
  local json n i label want run job name total=0 correct=0 code_miss=0 misses="" key
  declare -A cell=()
  json="$(python3 -I "$here/../autopilot/schema.py" json "$fixture" 2>/dev/null)" || die "cannot read $fixture"
  jq -e '(.runs | type) == "array" and (.runs | length) > 0 and all(.runs[];
      (.run | type) == "number" and (.date | type) == "string" and (.event | type) == "string"
      and (.jobs | type) == "array" and (.jobs | length) > 0 and all(.jobs[];
        (.job | type) == "number" and (.name | type) == "string" and .name != "" and (.reason | type) == "string" and .reason != ""
        and (.label | IN("INFRA", "KNOWN_FLAKE", "CODE")) and (.label != "KNOWN_FLAKE" or ((.flake | type) == "string" and .flake != ""))
        and (.excerpt | type) == "string" and (.excerpt | split("\n") | length) <= 40))' <<<"$json" >/dev/null \
    || die "invalid $fixture: each run needs run, date, event and jobs; each job job, name, label (INFRA|KNOWN_FLAKE|CODE, KNOWN_FLAKE with its flake id), reason and an excerpt of at most 40 lines"
  [ "$(jq '[.runs[].run] | length == (unique | length)' <<<"$json")" = true ] || die "invalid $fixture: a run is listed twice"
  n="$(jq '[.runs[].jobs[]] | length' <<<"$json")"
  for ((i = 0; i < n; i++)); do
    IFS=$'\t' read -r run job name label want < <(jq -r --argjson i "$i" \
      '[.runs[] | .run as $r | .jobs[] | {r: $r} + .][$i] | [.r, .job, .name, .label, (.flake // "")] | @tsv' <<<"$json")
    if [ -n "$want" ] && ! grep -qxF -e "$want" <<<"$(cut -f1 <<<"$flakes_tsv")"; then
      die "invalid $fixture: job $job is labeled KNOWN_FLAKE $want, which is not an entry of $flakes_file"
    fi
    jq -r --argjson i "$i" '[.runs[].jobs[]][$i].excerpt' <<<"$json" >"$tmp/excerpt.log"
    classify "$tmp/excerpt.log"
    total=$((total + 1))
    key="$label/$class"; cell[$key]=$((${cell[$key]:-0} + 1))
    if [ "$class" = "$label" ] && [ "$flake" = "$want" ]; then correct=$((correct + 1)); continue; fi
    [ "$label" = CODE ] && code_miss=$((code_miss + 1))
    misses+="miss: run $run job $job \"$name\": label $label${want:+ ($want)}, classified $class${flake:+ ($flake)}: $evidence"$'\n'
  done
  printf 'runs: %s\ntotal: %s\ncorrect: %s\naccuracy: %d.%d%%\n' "$(jq '.runs | length' <<<"$json")" \
    "$total" "$correct" $((correct * 100 / total)) $((correct * 1000 / total % 10))
  echo "confusion (label: classified counts):"
  for label in CODE KNOWN_FLAKE INFRA; do
    printf '  %-11s CODE %d, KNOWN_FLAKE %d, INFRA %d\n' "$label" \
      "${cell[$label/CODE]:-0}" "${cell[$label/KNOWN_FLAKE]:-0}" "${cell[$label/INFRA]:-0}"
  done
  printf '%s' "$misses"
  local rc=0
  [ $((correct * 10)) -ge $((total * 9)) ] || { echo "FAIL: accuracy below 90%"; rc=1; }
  [ "$code_miss" -eq 0 ] || { echo "FAIL: $code_miss CODE job(s) classified otherwise"; rc=1; }
  [ "$rc" -ne 0 ] || echo "PASS"
  exit "$rc"
}
[ -z "$fixture" ] || accuracy

repo="${REPO:-$(gh repo view --json nameWithOwner -q .nameWithOwner 2>/dev/null)}"
[ -n "$repo" ] || die "cannot tell the repository"
sha="$(gh pr view "$pr" --json headRefOid -q .headRefOid 2>/dev/null)" || sha=""
[ -n "$sha" ] || die "cannot read PR $pr"
run="$(gh api "repos/$repo/actions/runs?head_sha=$sha&per_page=50" \
  --jq "[.workflow_runs[] | select(.path | endswith(\"/$workflow\"))] | sort_by(.created_at) | last | .id // empty" 2>/dev/null)" || run=""
[ -n "$run" ] || die "no $workflow run for PR $pr at $sha"
jobs="$(gh api --paginate "repos/$repo/actions/runs/$run/jobs" --jq '.jobs[]' 2>/dev/null | jq -s . 2>/dev/null)" || jobs=""
[ -n "$jobs" ] && [ "$(jq 'length' <<<"$jobs" 2>/dev/null || echo 0)" -gt 0 ] || die "cannot read the jobs of run $run"

entries=()
while IFS=$'\t' read -r jid jname; do
  log="$tmp/$jid.log"
  gh run view "$run" --repo "$repo" --job "$jid" --log-failed >"$log" 2>/dev/null || : >"$log"
  [ -s "$log" ] || gh api "repos/$repo/actions/jobs/$jid/logs" >"$log" 2>/dev/null || : >"$log"
  classify "$log"
  entries+=("$(jq -cn --argjson id "$jid" --arg name "$jname" --arg class "$class" --arg ev "$evidence" \
    --arg flake "$flake" --arg issue "$issue" \
    '{id: $id, name: $name, class: $class, evidence: $ev} + (if $flake == "" then {} else {flake: $flake, issue: $issue} end)')")
done < <(jq -r '.[] | select((.conclusion == "failure" or .conclusion == "timed_out") and .name != "ci complete" and .name != "draft checks") | [.id, .name] | @tsv' <<<"$jobs")

all="$(printf '%s\n' "${entries[@]:-}" | sed '/^$/d' | jq -s '.')"
overall="$(jq -r 'map(.class) | if index("CODE") then "CODE" elif index("KNOWN_FLAKE") then "KNOWN_FLAKE" elif index("INFRA") then "INFRA" else "NONE" end' <<<"$all")"
# Under 4 KB: the worst jobs first, the rest counted.
out="$(jq -c --argjson pr "$pr" --argjson run "$run" --arg overall "$overall" --argjson max "$max_jobs" '
  def rank: {CODE: 0, KNOWN_FLAKE: 1, INFRA: 2}[.class];
  (sort_by(rank)) as $s
  | {pr: $pr, run: $run, overall: $overall, jobs: $s[:$max]}
    + (if ($s | length) > $max then {omitted: (($s | length) - $max)} else {} end)' <<<"$all")"
while [ "${#out}" -ge 4000 ] && [ "$max_jobs" -gt 1 ]; do
  max_jobs=$((max_jobs / 2))
  out="$(jq -c --argjson max "$max_jobs" '. as $o | .jobs |= .[:$max] | .omitted = (($all | length) - $max)' --argjson all "$all" <<<"$out")"
done
printf '%s\n' "$out"
[ "$overall" = CODE ] && exit 1
exit 0
