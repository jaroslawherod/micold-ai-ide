#!/usr/bin/env bash
# Record the answer to a supervised run's open escalation: one `decisions` item per question (By `user`, or `--by`),
# then `escalation` back to `None.`. The only writer of those rows. The ledger gets `decisions` items
# (schema.sh decision-add) and `escalation: None.`.
#
# Usage: answer.sh [--by <who>] <ledger> <answer-text>     (the text after the word `resume`)
#   --by <who>: the By cell of every row (default `user`; `supervisor` for `resume --by supervisor`)
#   a batch (`### Q<n>` subsections) takes one line per question, `<n>. <answer>` or `<n>: <answer>`
# Exit: 0 recorded (rows printed) · 2 batch answer misses or repeats a question number (ledger
#       unchanged) · 3 no open escalation (`ignored: no open escalation`, ledger unchanged)
# Contract: specs/1812-supervisor-run-status/contracts/supervised-escalation.md
set -uo pipefail
by=user
if [ "${1:-}" = "--by" ]; then
  [ $# -ge 2 ] && [ -n "$2" ] || { echo "usage: answer.sh [--by <who>] <ledger> <answer-text>" >&2; exit 2; }
  by="$2"; shift 2
fi
[ $# -eq 2 ] && [ -f "$1" ] || { echo "usage: answer.sh [--by <who>] <ledger> <answer-text>" >&2; exit 2; }
ledger="$1"; answer="$2"
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/ledger-of.sh"

cell() { tr '\n' ' ' <<<"$1" | sed 's/|/\\|/g; s/  */ /g; s/^ //; s/ $//'; }
field() {  # field <text> <name>: the first line of "- **<name>**: ..."
  sed -n "s/^- \*\*$2\*\*:[ ]*//p" <<<"$1" | head -1
}

esc="$(ledger_note "$ledger" escalation | grep -vE '^[[:space:]]*(```.*)?$')"
if [ -z "$esc" ] || [[ "$esc" == None.* ]]; then echo "ignored: no open escalation"; exit 3; fi

phase="$(phase_of "$ledger")"
last="$(ledger_json "$ledger" | jq -r '.decisions[]?.id' | grep -oE '[0-9]+' | sort -n | tail -1)"
n=${last:-0}
rows=""
add_row() {  # add_row <question> <answer> <evidence>
  n=$((n + 1))
  "$here/schema.sh" decision-add "$ledger" "$phase" "$1" "$2" "$by" "$3" >/dev/null || exit 2
  rows+="| D$n | $phase | $(cell "$1") | $(cell "$2") | $(cell "$by") | $(cell "$3") |"$'\n'
}

qs="$(grep -oE '^### Q[0-9]+' <<<"$esc" | grep -oE '[0-9]+')"
if [ -z "$qs" ]; then
  q="$(field "$esc" Question)"; [ -n "$q" ] || q="$(sed -n 1p <<<"$esc")"
  add_row "$q" "$answer" "answered $(date +%F)"
else
  parsed="$(awk '
    match($0, /^[ \t]*[0-9]+[.:][ \t]*/) { n = $0; sub(/^[ \t]*/, "", n); sub(/[^0-9].*$/, "", n)
      t = $0; sub(/^[ \t]*[0-9]+[.:][ \t]*/, "", t); cur = n; txt[n] = (n in txt ? txt[n] " " : "") t
      cnt[n]++; next }
    NF && cur != "" { txt[cur] = txt[cur] " " $0 }
    END { for (k in txt) printf "%s\t%d\t%s\n", k, cnt[k], txt[k] }' <<<"$answer")"
  bad=""
  for k in $qs; do
    c="$(awk -F'\t' -v k="$k" '$1 == k { print $2 }' <<<"$parsed")"
    [ -z "$c" ] && bad+="missing answer to question $k; "
    [ "${c:-0}" -gt 1 ] && bad+="question $k answered twice; "
  done
  [ -n "$bad" ] && { echo "answer.sh: ${bad%; }" >&2; echo "answer.sh: ${bad%; }"; exit 2; }
  for k in $qs; do
    block="$(awk -v k="$k" '/^### Q[0-9]+/ { m = $0; sub(/^### Q/, "", m); sub(/[^0-9].*$/, "", m); f = (m == k); next } f' <<<"$esc")"
    add_row "$(field "$block" Question)" "$(awk -F'\t' -v k="$k" '$1 == k { print $3 }' <<<"$parsed")" "answered $(date +%F), Q$k"
  done
fi

"$here/schema.sh" escalation "$ledger" clear || exit 2
printf '%s' "$rows"
