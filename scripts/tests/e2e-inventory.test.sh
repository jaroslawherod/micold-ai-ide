#!/usr/bin/env bash
# The registry of the one kind e2e (scripts/e2e/e2e-inventory.txt, #2657 FR-014..FR-017, contracts/e2e-inventory.md) against the
# shard scripts, the CI matrix and the spec's inventory. No cluster. `verify <root>` prints one line per breach and returns
# non-zero on any; the cases run it on the repository and on temporary copies with one breakage each, which must fail.
# A row left in the shard `pending-M2` (M2 of #2657 is built) is a breach. T037: the `local` script runs as
# parts, one matrix shard per part (`local-a` to `local-d`); the job's timeout is 25 minutes for every shard (SC-008).
# Rows the registry lists as `# retired|<ids>` (#2826) are not required of the spec.
# `verify_checks <root>` (#2850) does the same for scripts/ci/ci-kind-checks.txt: every kind test and script step is declared for pull
# requests or for the full set, once, and a full-set check has a twin that exists and a shard that leaves pull requests.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SPEC=specs/2657-local-stack-prod-chart/spec.md
failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }

# shard_script <shard>: the script that runs it (a part shard `<script>-<letter>` runs part <letter> of <script>).
shard_script() { case "$1" in prod) echo scripts/e2e/e2e-kind-prod.sh ;; local-[a-z]) echo scripts/e2e/e2e-kind-local.sh ;; *) echo "scripts/e2e-kind-$1.sh" ;; esac; }

# spec_rows <root>: the IDs of the spec's inventory rows.
spec_rows() {
  local spec="$1/$SPEC" retired
  retired=" $(sed -n 's/^# retired|//p' "$1/scripts/e2e/e2e-inventory.txt" | sed 's/ (.*//') "
  {
    grep -oE '^- \*\*[SLPM][0-9]+\*\*' "$spec" | grep -oE '[SLPM][0-9]+'
    grep -q '^- \*\*B1 to B3\*\*' "$spec" && printf 'B1\nB2\nB3\n'
  } | while read -r id; do case "$retired" in *" $id "*) ;; *) echo "$id" ;; esac; done
}

verify() {
  local root="$1" reg="$1/scripts/e2e/e2e-inventory.txt" bad=0 id shard desc script matrix s timeout
  [ -f "$reg" ] || { echo "no registry $reg"; return 1; }
  # A row is in one shard and the shard is written once.
  while IFS='|' read -r id shard desc; do
    [ -n "$id" ] || continue
    [ -n "$shard" ] || { echo "row $id has no shard"; bad=1; }
    [ "$(grep -c "^$id|" "$reg")" = 1 ] || { echo "row $id is registered more than once"; bad=1; }
    case "$shard" in pending-M2) echo "row $id is still pending M2"; bad=1; continue ;; esac
    script="$(shard_script "$shard")"
    [ -f "$root/$script" ] || { echo "row $id: shard $shard has no script $script"; bad=1; continue; }
    grep -qE "(run_check|check_ok|check_skip|check_fail|check_row|row[[:space:]]+[a-z])[[:space:]]+\"?$id\\b" "$root/$script" || { echo "row $id has no check call in $script"; bad=1; }
    # A part shard runs only its own `row <letter>` calls: another letter's row would be missing from its shard's run.
    case "$shard" in local-[a-z]) grep -qE "(^|[[:space:]])row[[:space:]]+${shard##*-}[[:space:]]+$id\\b" "$root/$script" || { echo "row $id is not run by part ${shard##*-} of $script"; bad=1; } ;; esac
  done < <(grep -v '^#' "$reg")
  # The matrix (scripts/ci/ci-kube-shards.json) and the registry list the same shards (pending rows aside).
  matrix="$(jq -r '."kube-prod-e2e"[].shard' "$root/scripts/ci/ci-kube-shards.json" | tr '\n' ' ')"
  for s in $matrix; do
    grep -qE "^[A-Z][0-9]+[a-z]?\|$s\|" "$reg" || { echo "matrix shard $s has no registry row"; bad=1; }
  done
  for s in $(grep -v '^#' "$reg" | cut -d'|' -f2 | sort -u | grep -v '^pending-M2$' || true); do
    case " $matrix " in *" $s "*) ;; *) echo "registry shard $s is not in the matrix"; bad=1 ;; esac
  done
  # SC-008: every shard has the one literal timeout of 25 minutes, never an expression that allows a longer one.
  timeout="$(awk '/^  kube-prod-e2e:/ {f=1; next} f && /^  [a-z]/ {f=0} f' "$root/.github/workflows/ci.yml" | grep -E '^    timeout-minutes:' | sed 's/^    timeout-minutes: *//')"
  [ "$timeout" = 25 ] || { echo "kube-prod-e2e timeout-minutes is '$timeout', not 25 (SC-008)"; bad=1; }
  # The old job and its script are gone.
  grep -q '^  local-stack-kind:' "$root/.github/workflows/ci.yml" && { echo "local-stack-kind is still a job of ci.yml"; bad=1; }
  [ ! -e "$root/scripts/local-stack/local-stack-kind-live.sh" ] || { echo "scripts/local-stack/local-stack-kind-live.sh still exists"; bad=1; }
  # Every spec row is in the registry.
  while read -r id; do
    grep -q "^$id|" "$reg" || { echo "spec row $id is missing from the registry"; bad=1; }
  done < <(spec_rows "$root")
  return "$bad"
}

verify_checks() {
  python3 -I - "$1" <<'PY'
import glob, json, os, re, sys

root = sys.argv[1]
problems = []
read = lambda path: open(os.path.join(root, path), encoding="utf-8").read()
FILE = "scripts/ci/ci-kind-checks.txt"

declared = {}
for line in read(FILE).splitlines():
    if not line.strip() or line.startswith("#"):
        continue
    f = [x.strip() for x in line.split("|")]
    if f[0] == "none":
        if f[1:] != ["edge", "*"]:
            problems.append("only the edge suite may run nowhere: %s" % line)
        continue
    if f[0] not in ("pr", "full") or len(f) != (3 if f[0] == "pr" else 6) or not all(f):
        problems.append("malformed row (%s): %s" % (FILE, line))
        continue
    key = (f[1], f[2])
    if key in declared:
        problems.append("%s|%s is declared more than once" % key)
    declared[key] = f[0]
    for twin in f[3].split() if f[0] == "full" else []:
        path, _, name = twin.rpartition("::")
        # A twin is a Rust test or, of what the chart renders, a render of a shell suite.
        case = r"\brender %s\b" if path.endswith(".test.sh") else r"\bfn %s\b"
        if not os.path.isfile(os.path.join(root, path)) or not re.search(case % re.escape(name), read(path)):
            problems.append("%s|%s: its twin %s does not exist" % (key + (twin,)))

found = set()
# The kind tests: each directory of crates/micold-e2e/tests is a suite; a file beside them is one when it asks for the cluster.
tests = os.path.join(root, "crates/micold-e2e/tests")
files = sorted(glob.glob(tests + "/**/*.rs", recursive=True))
# A `#[path = "x.rs"] mod name;` beside x.rs gives its tests the module of the file that declares it, then `name`.
aliases = {}
for path in files:
    parts = os.path.relpath(path, tests)[:-3].split(os.sep)
    for target, name in re.findall(r'^#\[path = "(\w+)\.rs"\]\s*(?:pub(?:\([a-z]+\))? )?mod (\w+);', open(path, encoding="utf-8").read(), re.M):
        aliases[os.path.join(os.path.dirname(path), target + ".rs")] = [p for p in parts[1:] if p not in ("main", "mod")] + [name]
for path in files:
    parts = os.path.relpath(path, tests)[:-3].split(os.sep)
    text = open(path, encoding="utf-8").read()
    if parts[0] == "edge" or (len(parts) == 1 and "cluster_or_skip" not in text):
        continue
    if re.search(r"^\s*(pub(\([a-z]+\))? )?mod \w+ \{|macro_rules!", text, re.M):
        problems.append("%s has an inline module or a macro: this check cannot name its tests, use a file" % "/".join(parts))
    module = aliases.get(path, [p for p in parts[1:] if p not in ("main", "mod")])
    names = re.findall(r"^\s*#\[(?:\w+::)*test\b[^\n]*\]\s*(?:(?:#\[[^\n]*\]|//[^\n]*)\s*)*(?:pub )?(?:async )?fn (\w+)", text, re.M)
    if len(names) != len(re.findall(r"^\s*#\[(?:\w+::)*test\b", text, re.M)):
        problems.append("%s: a test whose name this check cannot read" % "/".join(parts))
    found.update((parts[0], "::".join(module + [n])) for n in names)
# The steps of the scripts: the id each `*_fail "<id> ..."` call and each row starts with.
HARNESS = {"needs", "setup", "units", "MICOLD_E2E_LISTENER_PART", "$4"}
for path in sorted(glob.glob(os.path.join(root, "scripts/e2e/e2e-kind*.sh"))):
    script = os.path.basename(path)
    if script == "e2e-kind-common.sh":
        continue
    text = re.sub(r"^\s*#.*$", "", open(path, encoding="utf-8").read(), flags=re.M)
    for step in re.findall(r"\b[a-z]+_fail \"([^\s\":]*)", text):
        if re.fullmatch(r"[A-Z][0-9]*[a-z]?|leak", step):
            found.add((script, step))
        elif step not in HARNESS:
            problems.append("%s: a failure that starts with '%s' and not with a step's id" % (script, step))
    for step in re.findall(r"\b(?:run_check|check_(?:ok|skip|fail|row)|row\s+[a-z])\s+\"?([A-Z][0-9]+[a-z]?)\b", text):
        found.add((script, step))
    if script == "e2e-kind.sh":
        found.update((script, "breakage-" + b) for b in re.search(r'^BREAKAGES="([^"]*)"', text, re.M).group(1).split())
        found.update((script, w) for w in re.findall(r'\[ "\$\{MICOLD_E2E_([A-Z_]+):-0\}" = 1 \]', text))
for key in sorted(found - set(declared)):
    problems.append("%s|%s is declared neither for pull requests nor for the full set (%s)" % (key + (FILE,)))
for key in sorted(set(declared) - found):
    problems.append("%s|%s is declared and does not exist" % key)

# libtest matches substrings: a name inside another one would run, or skip, both.
for a in sorted(declared):
    for b in sorted(declared):
        if a != b and a[0] == b[0] and not a[0].endswith(".sh") and a[1] in b[1]:
            problems.append("%s|%s is part of the name of %s" % (a + (b[1],)))
# A full-set check leaves pull requests only when its shard or its script knows it.
full = {k for k, scope in declared.items() if scope == "full"}
legs = json.loads(read("scripts/ci/ci-kube-shards.json"))["kube-e2e"]
# #2852: a script whose steps run in both sets has a shard of each, which its switch starts.
SWITCH = {"e2e-kind-listener.sh": "listener", "e2e-kind-coordinator.sh": "coordinator", "e2e-kind-units.sh": "units"}
for script, switch in SWITCH.items():
    scopes = {scope for (g, _), scope in declared.items() if g == script}
    sets = {"pr" if leg.get("set") == "pr" else "full" for leg in legs if leg.get(switch) == "1"}
    if not scopes <= sets:
        problems.append("%s has steps declared %s: its shards run the sets %s" % (script, sorted(scopes), sorted(sets)))
prs = [leg["shard"] for leg in legs if leg.get("set") == "pr"]
if len(prs) > 2:
    problems.append("a pull request starts at most two kind jobs for the orchestrator, not %s" % prs)
for suite in sorted({g for g, _ in full}):
    if suite.endswith(".sh"):
        if suite not in SWITCH:
            problems.append("%s has steps declared for the full set and no shard of its own there" % suite)
        for step in sorted(c for g, c in full if g == suite):
            if not re.search(r"\bkind_step %s \"?%s\b" % (re.escape(suite), re.escape(step)), read("scripts/e2e/" + suite)):
                problems.append("%s|%s is declared for the full set, but the script runs it without kind_step" % (suite, step))
        continue
    runs = [leg for leg in legs if suite in leg["suites"].split(",")]
    # #2996: a suite of the full set alone can be split by its libtest arguments instead; scripts/tests/e2e-images.test.sh checks that
    # they cover it.
    split = bool(runs) and all(suite + "_args" in leg and "set" not in leg for leg in runs)
    sets = ["full"] if split else sorted(str(leg.get("set")) for leg in runs)
    if sets not in (["full", "pr"], ["full"]):
        problems.append("suite %s has full-set tests: it needs one shard with set pr and one with set full, not %s" % (suite, sets))
    elif sets == ["full"] and any(g == suite and scope == "pr" for (g, _), scope in declared.items()):
        problems.append("suite %s has pull request tests and no shard with set pr" % suite)
print("\n".join(problems))
sys.exit(1 if problems else 0)
PY
}

# copy_tree <dest>: the files verify and verify_checks read.
copy_tree() {
  local d="$1" f
  for f in scripts/e2e/e2e-inventory.txt scripts/ci/ci-kube-shards.json scripts/ci/ci-kind-checks.txt .github/workflows/ci.yml "$SPEC" \
    $(cd "$ROOT" && ls scripts/e2e/e2e-kind*.sh && find crates/micold-e2e/tests -name '*.rs') \
    $(grep '^full|' "$ROOT/scripts/ci/ci-kind-checks.txt" | cut -d'|' -f4 | tr ' ' '\n' | sed 's/::[^:]*$//' | sort -u); do
    mkdir -p "$d/$(dirname "$f")"
    [ ! -e "$ROOT/$f" ] || cp "$ROOT/$f" "$d/$f"
  done
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

if out="$(verify "$ROOT")"; then pass "the repository's registry, scripts, matrix and spec agree"; else fail "the repository: $out"; fi

if out="$(verify_checks "$ROOT")"; then pass "every kind test and script step is declared, and each full-set check has its twin"; else fail "scripts/ci/ci-kind-checks.txt: $out"; fi

# expect_breach <name> <pattern> [verify_checks]: verify on the copy must fail and name the pattern.
expect_breach() {
  local out
  if out="$("${3:-verify}" "$tmp/t")"; then fail "$1: passed"; elif grep -q -- "$2" <<<"$out"; then pass "$1"; else fail "$1: $out"; fi
  rm -rf "$tmp/t"
}
mk() { mkdir "$tmp/t"; copy_tree "$tmp/t"; }

mk; sed -i 's/check_ok L07\b/check_ok X07/; s/run_check L07\b/run_check X07/; s/check_row L07\b/check_row X07/; s/row a L07\b/row a X07/' "$tmp/t/scripts/e2e/e2e-kind-local.sh"
expect_breach "a row without a check call fails" "row L07 has no check call"
mk; printf 'L07|prod|duplicate\n' >>"$tmp/t/scripts/e2e/e2e-inventory.txt"
expect_breach "a row in two shards fails" "row L07 is registered more than once"
mk; sed -i 's/^L07|local-a|/L07||/' "$tmp/t/scripts/e2e/e2e-inventory.txt"
expect_breach "a row in no shard fails" "row L07 has no shard"
mk; jq '."kube-prod-e2e" += [{shard: "extra"}]' "$ROOT/scripts/ci/ci-kube-shards.json" >"$tmp/t/scripts/ci/ci-kube-shards.json"
expect_breach "a matrix shard without rows fails" "matrix shard extra has no registry row"
mk; jq 'del(."kube-prod-e2e"[] | select(.shard == "local-a"))' "$ROOT/scripts/ci/ci-kube-shards.json" >"$tmp/t/scripts/ci/ci-kube-shards.json"
expect_breach "a registry shard missing from the matrix fails" "registry shard local-a is not in the matrix"
mk; sed -i 's/row d L23 /row d X23 /' "$tmp/t/scripts/e2e/e2e-kind-local.sh"
expect_breach "a restart row without a check call fails" "row L23 has no check call"
mk; printf '  local-stack-kind:\n    runs-on: x\n' >>"$tmp/t/.github/workflows/ci.yml"
expect_breach "local-stack-kind still a job fails" "local-stack-kind is still a job"
mk; sed -i '/^P4|/d' "$tmp/t/scripts/e2e/e2e-inventory.txt"
expect_breach "a spec row missing from the registry fails" "spec row P4 is missing"
mk; sed -i 's/^L09|local-a|/L09|pending-M2|/' "$tmp/t/scripts/e2e/e2e-inventory.txt"
expect_breach "a row still pending M2 fails" "row L09 is still pending M2"

mk; sed -i '/^  kube-prod-e2e:/,/^  kube-policy:/ s/^    timeout-minutes: .*/    timeout-minutes: ${{ matrix.shard == '"'"'local-a'"'"' \&\& 35 || 25 }}/' "$tmp/t/.github/workflows/ci.yml"
expect_breach "a shard timeout longer than 25 minutes fails" "timeout-minutes is .*not 25"
mk; sed -i 's/row a L26 /row a X26 /' "$tmp/t/scripts/e2e/e2e-kind-local.sh"
expect_breach "the desk's row without a check call fails" "row L26 has no check call"
# L26 drives a browser: its leg installs the client's packages and Chromium before the stack's script runs.
leg="$(sed -n '/^  kube-prod-e2e:/,/^  kube-policy:/p' "$ROOT/.github/workflows/ci.yml")"
if grep -q 'playwright-install.sh chromium' <<<"$leg" && grep -q "matrix.shard == 'local-a'" <<<"$leg"; then pass "the local-a leg installs a browser"; else fail "the local-a leg installs no browser for L26"; fi
# #3368: its system packages come from the cache `client-e2e (chromium)` saves on main, not from the mirror.
web="$(sed -n '/^  client-e2e:/,/^  client-e2e-real:/p' "$ROOT/.github/workflows/ci.yml")"
for field in path key restore-keys; do
  want="$(sed -n "/actions\/cache\/restore@/,/run:/ s/^ *$field: //p" <<<"$web" | sed 's/\${{ matrix\.browser }}/chromium/')"
  got="$(sed -n "/actions\/cache\/restore@/,/run:/ s/^ *$field: //p" <<<"$leg")"
  if [ -n "$want" ] && [ "$got" = "$want" ]; then pass "the local-a leg restores the package cache: $field"; else fail "the local-a leg's package cache $field is '$got', not '$want'"; fi
done
if grep -q 'PLAYWRIGHT_DEB_CACHE: /home/runner/.cache/apt-debs' <<<"$leg"; then pass "the local-a leg's install uses the package cache"; else fail "the local-a leg's install ignores the package cache"; fi
mk; sed -i 's/^L15|local-b|/L15|local-e|/' "$tmp/t/scripts/e2e/e2e-inventory.txt"
expect_breach "a registry shard with no matrix leg fails" "registry shard local-e is not in the matrix"
mk; sed -i 's/row b L15 /row b X15 /' "$tmp/t/scripts/e2e/e2e-kind-local.sh"
expect_breach "a part's row without a check call fails" "row L15 has no check call"

mk; sed -i 's/row b L18 /row a L18 /' "$tmp/t/scripts/e2e/e2e-kind-local.sh"
expect_breach "a row run by another part than its shard's fails" "row L18 is not run by part b"
# #3355: L18 left part a, where L11 had just reset the stack; in part b a cluster and its data are still there.
mkdir -p "$tmp/stub/scripts/local-stack"
printf '#!/bin/sh\necho "$1" >>"%s"\n' "$tmp/stub/calls" >"$tmp/stub/scripts/local-stack/local-stack.sh"
chmod +x "$tmp/stub/scripts/local-stack/local-stack.sh"
(
  ROOT="$tmp/stub"
  up() { echo up >>"$tmp/stub/calls"; return 1; }
  eval "$(sed -n '/^no_static_daemons() {/,/^}/p' "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)/scripts/e2e/e2e-kind-local.sh")"
  no_static_daemons
) >/dev/null 2>&1
if [ "$(tr '\n' ' ' <"$tmp/stub/calls")" = "reset up " ]; then pass "L18 resets the stack before its start"; else fail "L18 does not reset the stack before its start: $(cat "$tmp/stub/calls" 2>&1)"; fi

# #2850: the declarations. Each case breaks one thing in a copy.
decl="$tmp/t/scripts/ci/ci-kind-checks.txt"
undeclared() { expect_breach "$1" "$2" verify_checks; }
mk; undeclared_test='#[test]\nfn a_new_kind_test() {}\n'; printf "$undeclared_test" >>"$tmp/t/crates/micold-e2e/tests/auth/sockets.rs"
undeclared "a kind test nobody declared fails" "auth|sockets::a_new_kind_test is declared neither for pull requests nor for the full set"
mk; mkdir -p "$tmp/t/crates/micold-e2e/tests/fresh"; printf "$undeclared_test" >"$tmp/t/crates/micold-e2e/tests/fresh/main.rs"
undeclared "a new suite nobody declared fails" "fresh|a_new_kind_test is declared neither"
mk; printf '// cluster_or_skip\n#[tokio::test(flavor = "multi_thread")]\nasync fn alone() {}\n' >"$tmp/t/crates/micold-e2e/tests/loose.rs"
undeclared "a kind test in a file beside the suites fails" "loose|alone is declared neither"
mk; echo 'mod inner { #[test] fn hidden() {} }' >>"$tmp/t/crates/micold-e2e/tests/auth/sockets.rs"
undeclared "a kind test this check cannot name fails" "auth/sockets has an inline module"
mk; echo 'listener_fail "A11 a new step"' >>"$tmp/t/scripts/e2e/e2e-kind-listener.sh"
undeclared "a script step nobody declared fails" "e2e-kind-listener.sh|A11 is declared neither"
mk; echo 'prov_fail "a check with no id"' >>"$tmp/t/scripts/e2e/e2e-kind.sh"
undeclared "a script failure with no step id fails" "e2e-kind.sh: a failure that starts with 'a'"
mk; echo 'row a L99 new_row' >>"$tmp/t/scripts/e2e/e2e-kind-local.sh"
undeclared "a row nobody declared fails" "e2e-kind-local.sh|L99 is declared neither"
mk; sed -i 's/^BREAKAGES="/BREAKAGES="newone /' "$tmp/t/scripts/e2e/e2e-kind.sh"
undeclared "a seeded breakage nobody declared fails" "e2e-kind.sh|breakage-newone is declared neither"
mk; echo 'pr|ops|gone::test' >>"$decl"
undeclared "a declared test that does not exist fails" "ops|gone::test is declared and does not exist"
mk; echo 'none|ops|*' >>"$decl"
undeclared "a second suite that runs nowhere fails" "only the edge suite may run nowhere"
mk; sed -i 's/^full|auth|\(refresh::refresh_needs[^|]*\)|.*/full|auth|\1/' "$decl"
undeclared "a full-set test with no twin fails" "malformed row"
mk; sed -i 's/^\(full|auth|refresh::refresh_needs[^|]*|[^|]*\)|/\1_renamed|/' "$decl"
undeclared "a twin that does not exist fails" "its twin .*_renamed does not exist"
mk; grep '^pr|link|' "$ROOT/scripts/ci/ci-kind-checks.txt" | sed -n 1p >>"$decl"
undeclared "a test declared twice fails" "is declared more than once"
mk; sed -i 's/^pr|e2e-kind-listener.sh|A5$/full|e2e-kind-listener.sh|A5|scripts\/x.rs::y|f|g/' "$decl"
undeclared "a full-set step its script does not ask about fails" "e2e-kind-listener.sh|A5 is declared for the full set, but the script runs it without kind_step"
mk; jq 'del(."kube-e2e"[] | select(.shard == "auth2"))' "$ROOT/scripts/ci/ci-kube-shards.json" >"$tmp/t/scripts/ci/ci-kube-shards.json"
undeclared "full-set tests no shard runs fail" "suite auth has full-set tests: it needs one shard with set pr and one with set full"

mk; jq 'del(."kube-e2e"[] | select(.shard == "workers2") | .workers_args)' "$ROOT/scripts/ci/ci-kube-shards.json" >"$tmp/t/scripts/ci/ci-kube-shards.json"
undeclared "a split suite with a shard that says nothing of its part fails (#2996)" "suite workers has full-set tests: it needs one shard with set pr and one with set full"

mk; jq '(."kube-e2e"[] | select(.shard == "coordinator") | .units) = "0"' "$ROOT/scripts/ci/ci-kube-shards.json" >"$tmp/t/scripts/ci/ci-kube-shards.json"
undeclared "full-set steps no shard runs fail (#2852)" "e2e-kind-units.sh has steps declared \['full'\]: its shards run the sets \[\]"
mk; jq '(."kube-e2e"[] | select(.shard == "provisioning") | .listener) = "0"' "$ROOT/scripts/ci/ci-kube-shards.json" >"$tmp/t/scripts/ci/ci-kube-shards.json"
undeclared "pull request steps only the full set runs fail (#2852)" "e2e-kind-listener.sh has steps declared \['full', 'pr'\]: its shards run the sets \['full'\]"
mk; jq '."kube-e2e" += [{shard: "third", suites: "ops", set: "pr"}]' "$ROOT/scripts/ci/ci-kube-shards.json" >"$tmp/t/scripts/ci/ci-kube-shards.json"
undeclared "a third kind job of a pull request fails (#2852)" "at most two kind jobs for the orchestrator"
mk; sed -i 's/::dimage|/::nosuch|/' "$decl"
undeclared "a twin a shell suite does not render fails" "its twin scripts/tests/chart-listener.test.sh::nosuch does not exist"

exit "$failures"
