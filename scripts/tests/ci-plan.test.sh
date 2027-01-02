#!/usr/bin/env bash
# Drives scripts/ci/ci-plan.sh (#2382) over crafted diffs, each in a throwaway repository whose
# .gitattributes is copied from this one. `cargo metadata` is stubbed by a fixture
# (CI_PLAN_METADATA): core <- daemon <- e2e, and a leaf crate `tool`. Nothing is compiled.
#
# The invariant: every doubt (error, unknown path, empty or unreadable diff, an event other than a pull request or a push,
# ci:full) prints the full plan, never a smaller one.
set -uo pipefail
# CI runs this on a push to main, where GITHUB_EVENT_NAME=push; the cases below set the event
# themselves through $ENVV, so none may inherit one (#2582).
unset EVENT GITHUB_EVENT_NAME
ROOT="$(git rev-parse --show-toplevel)"
PLAN="$ROOT/scripts/ci/ci-plan.sh"
ATTRS="$ROOT/.gitattributes"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0
cases=0

cat >"$work/metadata.json" <<'JSON'
{"workspace_root":"/ws","packages":[
 {"name":"core","manifest_path":"/ws/crates/core/Cargo.toml","dependencies":[{"name":"serde","path":null}]},
 {"name":"daemon","manifest_path":"/ws/crates/daemon/Cargo.toml","dependencies":[{"name":"core","path":"/ws/crates/core"}]},
 {"name":"e2e","manifest_path":"/ws/crates/e2e/Cargo.toml","dependencies":[{"name":"daemon","path":"/ws/crates/daemon"}]},
 {"name":"tool","manifest_path":"/ws/crates/tool/Cargo.toml","dependencies":[]}]}
JSON

# new_repo: a seeded repository; echoes its path.
new_repo() {
  local d
  d="$(mktemp -d -p "$work")"
  git -C "$d" init -q
  git -C "$d" config user.email t@example.com
  git -C "$d" config user.name t
  git -C "$d" config commit.gpgsign false
  cp "$ATTRS" "$d/.gitattributes"
  echo 'crates/core/** micold-daemon-runtime' >>"$d/.gitattributes" # as micold-core here: it floors the e2e plan
  echo 'crates/e2e/** micold-kube' >>"$d/.gitattributes"                # as micold-e2e: its tests are the kind suites
  mkdir -p "$d/scripts/tests"
  : >"$d/scripts/tests/alpha.test.sh"
  : >"$d/scripts/tests/beta.test.sh"
  echo './lib.sh' >"$d/scripts/alpha.sh"
  : >"$d/scripts/lib.sh"
  : >"$d/scripts/tests/lib.test.sh"
  git -C "$d" add -A
  git -C "$d" commit -qm seed
  echo "$d"
}

# plan <name> <jq-expression-that-must-be-true> <path>... : commit the paths, run the plan, check it.
# EXTRA env words go in $ENVV (e.g. "EVENT=push").
ENVV=""
plan() {
  local name="$1" expr="$2"; shift 2
  local d out p
  d="$(new_repo)"
  for p in "$@"; do mkdir -p "$d/$(dirname "$p")"; echo "$RANDOM" >"$d/$p"; done
  git -C "$d" add -A
  git -C "$d" commit -qm change
  out="$(cd "$d" && env $ENVV CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD~1 HEAD 2>/dev/null)"
  check "$name" "$expr" "$out"
}
check() {
  cases=$((cases + 1))
  if jq -e "$2" <<<"$3" >/dev/null 2>&1; then printf 'ok   %s\n' "$1"
  else failures=$((failures + 1)); printf 'FAIL %s: %s\n%s\n' "$1" "$2" "$3"; fi
}

# Leaf crate: only itself.
plan "leaf crate" '.full == false and .rust.crates == ["tool"] and .rust.run_lint
  and .rust.run_mutants and .client.jest == [] and .shell == [] and .kube == false' crates/tool/src/lib.rs
# Shared crate: its reverse dependencies follow.
plan "shared crate" '.rust.crates == ["core","daemon","e2e"] and (.full | not)' crates/core/src/lib.rs
plan "middle crate" '.rust.crates == ["daemon","e2e"]' crates/daemon/src/x.rs
# Non-source file of a crate: selected, no mutants.
plan "crate non-source" '.rust.crates == ["tool"] and (.rust.run_mutants | not)' crates/tool/README.txt
# Whole-workspace triggers.
for f in Cargo.lock Cargo.toml rust-toolchain.toml clippy.toml .cargo/config.toml crates/tool/build.rs; do
  plan "whole workspace: $f" '.rust.crates == ["core","daemon","e2e","tool"] and (.full | not)' "$f"
done
# Client only: no Rust, jest and e2e selected by file.
plan "client source" '.rust.crates == [] and (.rust.run_lint | not) and (.rust.run_mutants | not)
  and .client.jest == ["apps/client/src/a/b.ts"] and .client.e2e == ["*"] and (.full | not)
  and (.e2e.images | not) and .e2e.kube == [] and .e2e.browsers == ["chromium"]' apps/client/src/a/b.ts
plan "client jest test only" '.client.jest == ["apps/client/tests/a.test.ts"] and .client.e2e == []' apps/client/tests/a.test.ts
plan "client e2e spec only" '.client.jest == [] and .client.e2e == ["apps/client/e2e/x.spec.ts"] and (.e2e.images | not)' apps/client/e2e/x.spec.ts
plan "client config" '.client.jest == ["*"] and .client.e2e == ["*"] and .rust.crates == []' apps/client/package.json
# Shell suites by path.
plan "script with a suite" '.shell == ["alpha.test.sh"]' scripts/alpha.sh
plan "script another script calls" '.shell == ["alpha.test.sh","beta.test.sh","lib.test.sh"]' scripts/lib.sh
plan "suite file" '.shell == ["beta.test.sh"]' scripts/tests/beta.test.sh
plan "script without a suite" '.shell == ["alpha.test.sh","beta.test.sh","lib.test.sh"]' scripts/gamma.sh
# #2463: a path only the shell suites read selects no crate, unless a crate names it.
plan "script alone builds no crate" '.rust.crates == [] and (.full | not)' scripts/alpha.sh
for f in site/index.html evals/a.yaml .claude/settings.json; do
  plan "shell-only path: $f" '.rust.crates == [] and (.shell | length) == 3 and (.full | not)' "$f"
done
# #2716: ci/flakes.yaml is read by scripts/ci/ci-triage.sh only: its suite, no crate, not the full plan.
plan "ci/flakes.yaml runs the triage suite only" '.shell == ["ci-triage.test.sh"] and .rust.crates == [] and (.full | not) and (.docs_only | not)' ci/flakes.yaml
# #3060: the flow framework: its own suites, the crates whose tests read it, the jobs that build it into images.
plan "flow/ runs its suites and the crates that read it" '.rust.crates == ["micold-core","micold-orchestrator"] and .kube and (.full | not)
  and .shell == ["autopilot-epic-both-ways.test.sh","autopilot-moved.test.sh","flow-own.test.sh","flow-plugin-smoke.test.sh","flow.test.sh"]
  and .e2e.kube == ["core"]' flow/micold_flow/__init__.py
# #3062: `client e2e real` runs when the plan needs the Rust jobs or the client's: a change under crates/, flow/ or
# apps/client/. A change of documentation alone selects neither.
for f in crates/tool/src/lib.rs flow/presets/light.toml flow/steps/build/instructions.md apps/client/src/a.ts apps/client/e2e/x.spec.ts; do
  plan "the real browser tests are selected by $f" '(.rust.crates | length > 0) or (.client.jest | length > 0) or (.client.e2e | length > 0)' "$f"
done
plan "the real browser tests are not selected by documentation" '.rust.crates == [] and .client.jest == [] and .client.e2e == []' docs/index.md
for f in packaging/sandbox/Containerfile scripts/checks/flow-plugin-smoke.{sh,py} crates/micold-e2e/src/bin/micold-fake-model.rs; do
  [ -f "$ROOT/$f" ] || { echo "FAIL  $f does not exist"; failures=$((failures + 1)); }
  plan "$f runs the job that checks the framework in the images" '.e2e.images and .e2e.kube == ["core"]' "$f"
done
# The workers suite on kind reads the fake model too.
f=crates/micold-e2e/src/sessions/fake_model.rs
[ -f "$ROOT/$f" ] || { echo "FAIL  $f does not exist"; failures=$((failures + 1)); }
plan "$f runs that job and the workers shard" '.e2e.images and .e2e.kube == ["core","workers"]' "$f"
plan "mise.toml still builds the workspace" '.rust.crates == ["core","daemon","e2e","tool"]' mise.toml
# seeded <name> <expr> <seed-path> <seed-text> <changed-path>...: commit a seed file first, then change the paths.
seeded() {
  local d out
  d="$(new_repo)"; mkdir -p "$d/$(dirname "$3")"; printf '%s\n' "$4" >"$d/$3"
  git -C "$d" add -A; git -C "$d" commit -qm seed2
  local p
  for p in "${@:5}"; do mkdir -p "$d/$(dirname "$p")"; echo "$RANDOM" >>"$d/$p"; done
  git -C "$d" add -A; git -C "$d" commit -qm change
  out="$(cd "$d" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD~1 HEAD 2>/dev/null)"
  check "$1" "$2" "$out"
}
# #3062: what moved exists once. A change under flow/ (above) or of an autopilot script runs the check of the list,
# also where the script has a suite of its own.
seeded "an autopilot script runs the check of what moved" '.shell == ["autopilot-moved.test.sh","delta.test.sh"]' \
  scripts/tests/delta.test.sh ':' scripts/autopilot/delta.sh
seeded "a script a crate test reads selects that crate alone (#3205)" '.rust.crates == ["core"] and (.full | not)' \
  crates/core/tests/t.rs 'include_str!("../../../scripts/alpha.sh")' scripts/alpha.sh
seeded "a fixture naming only the file name builds no crate" '.rust.crates == [] and (.full | not)' \
  crates/core/tests/fixtures/f.jsonl 'Follow SKILL.md.' .claude/skills/x/SKILL.md
seeded "a crate source joining the file name selects the crate and its dependents (#3205)" '.rust.crates == ["core","daemon","e2e"]' \
  crates/core/src/lib.rs 'dir.join("alpha.sh")' scripts/alpha.sh
# #3205: a file crates read selects the readers; a reader outside every crate is a doubt: the workspace.
seeded "a script a file of no crate names builds the workspace" '.rust.crates == ["core","daemon","e2e","tool"]' \
  crates/shared/x.rs 'scripts/alpha.sh' scripts/alpha.sh
seeded "a doc read by a test selects that crate alone" '.rust.crates == ["core"]' \
  crates/core/tests/t.rs 'marked_section("docs/user-guide/agent-tools.md")' docs/user-guide/agent-tools.md
seeded "a skill a crate source names by full path selects its readers" '.rust.crates == ["daemon","e2e"]' \
  crates/daemon/src/lib.rs '".claude/skills/x/SKILL.md"' .claude/skills/x/SKILL.md scripts/beta.sh
seeded "a skill a source names by file name only builds no crate" '.rust.crates == [] and (.full | not)' \
  crates/core/src/lib.rs 'join("SKILL.md")' .claude/skills/x/SKILL.md scripts/beta.sh
plan "protocol files no crate reads build no crate" '.rust.crates == [] and (.full | not) and (.shell | length) == 3' packages/protocol/src/api.ts
seeded "a protocol schema read by a test selects that crate alone" '.rust.crates == ["core"]' \
  crates/core/tests/t.rs '"../../packages/protocol/schema/s.json"' packages/protocol/schema/s.json
# #3205: a crate's tests are no part of what its dependents build.
plan "a test change selects its crate alone, and no e2e job" '.rust.crates == ["core"] and .rust.run_mutants and .e2e.kube == [] and (.e2e.images | not)' crates/core/tests/x.rs
seeded "a test file another crate includes selects that crate too" '.rust.crates == ["core","tool"]' \
  crates/tool/tests/main.rs '#[path = "../../core/tests/support/w.rs"]' crates/core/tests/support/w.rs
seeded "and a file beside an included one (a nested module)" '.rust.crates == ["core","tool"]' \
  crates/tool/tests/main.rs '#[path = "../../core/tests/support/w.rs"]' crates/core/tests/support/nested.rs
seeded "a fixture another crate's source includes selects its dependents too" '.rust.crates == ["core","daemon","e2e","tool"]' \
  crates/core/src/lib.rs 'include_str!("../../tool/tests/fixtures/s.json")' crates/tool/tests/fixtures/s.json
seeded "a test file the crate's own source includes selects the dependents" '.rust.crates == ["core","daemon","e2e"] and .e2e.images' \
  crates/core/src/lib.rs '#[path = "../tests/support/s.rs"]' crates/core/tests/support/s.rs
seeded "a comment naming a test file or a script reads nothing" '.rust.crates == ["core"]' \
  crates/tool/src/lib.rs '  //! see core/tests/x.rs and scripts/alpha.sh' crates/core/tests/x.rs scripts/alpha.sh
plan "a test of the e2e crate is a kind suite: it keeps the kind jobs" '.e2e.images and (.e2e.kube | index("core") != null)' crates/e2e/tests/gateway/x.rs
seeded "a test file a kind suite includes keeps the kind jobs" '.e2e.images' \
  crates/e2e/tests/s/main.rs '#[path = "../../../core/tests/support/w.rs"]' crates/core/tests/support/w.rs
# A file that includes an includer of the changed file compiles it too.
d="$(new_repo)"; mkdir -p "$d/crates/daemon/tests/support" "$d/crates/tool/tests"
echo '#[path = "../../../core/tests/support/w.rs"]' >"$d/crates/daemon/tests/support/c.rs"
echo '#[path = "../../daemon/tests/support/c.rs"]' >"$d/crates/tool/tests/main.rs"
git -C "$d" add -A; git -C "$d" commit -qm seed2
mkdir -p "$d/crates/core/tests/support"; echo x >"$d/crates/core/tests/support/w.rs"; git -C "$d" add -A; git -C "$d" commit -qm change
out="$(cd "$d" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD~1 HEAD 2>/dev/null)"
check "a test file included through a third crate is followed" '.rust.crates == ["core","daemon","tool"]' "$out"
seeded "a crate change runs the suites naming it" '.shell == ["beta.test.sh"] and .rust.crates == ["tool"]' \
  scripts/tests/beta.test.sh 'cargo build -p tool # crates/tool' crates/tool/src/lib.rs
seeded "a crate change runs the suites naming a dependent" '.shell == ["beta.test.sh"]' \
  scripts/tests/beta.test.sh 'reads crates/e2e' crates/core/src/lib.rs
# #3370: a source another crate reads by path selects the reader, dependency or not, and not the reader's dependents.
seeded "a source another crate's test reads selects that crate too" '.rust.crates == ["core","tool"]' \
  crates/core/tests/t.rs 'read("crates/tool/src/a.rs")' crates/tool/src/a.rs
seeded "a source under a directory another crate's test reads selects that crate too" '.rust.crates == ["core","tool"]' \
  crates/core/tests/t.rs 'join("crates/tool/src")' crates/tool/src/deep/b.rs
seeded "a source beside the one another crate's test reads selects no reader" '.rust.crates == ["tool"]' \
  crates/core/tests/t.rs 'read("crates/tool/src/a.rs")' crates/tool/src/b.rs
seeded "a test that walks every crate runs with a changed crate source" '.rust.crates == ["core","tool"]' \
  crates/core/tests/walk.rs '//! ci-reads: every crate' crates/tool/src/a.rs
seeded "a test that walks every crate runs with a changed crate test" '.rust.crates == ["core","tool"]' \
  crates/core/tests/walk.rs '//! ci-reads: every crate' crates/tool/tests/x.rs
seeded "and not with a crate file that is not Rust" '.rust.crates == ["tool"]' \
  crates/core/tests/walk.rs '//! ci-reads: every crate' crates/tool/README.txt
# #3370, over the sources of this checkout, with the workspace's path dependencies as they are: micold-daemon's tests use
# micold-e2e's fakes, and micold-e2e depends on no product crate that the daemon does not (#3492).
cat >"$work/real.json" <<'JSON'
{"workspace_root":"/ws","packages":[
 {"name":"micold-core","manifest_path":"/ws/crates/micold-core/Cargo.toml","dependencies":[]},
 {"name":"micold-daemon","manifest_path":"/ws/crates/micold-daemon/Cargo.toml","dependencies":[{"name":"micold-core","path":"x"},{"name":"micold-e2e","path":"x"}]},
 {"name":"micold-orchestrator","manifest_path":"/ws/crates/micold-orchestrator/Cargo.toml","dependencies":[{"name":"micold-daemon","path":"x"}]},
 {"name":"micold-e2e","manifest_path":"/ws/crates/micold-e2e/Cargo.toml","dependencies":[{"name":"micold-core","path":"x"}]}]}
JSON
# The fixture above says so; the manifest has to agree.
cases=$((cases + 1))
if grep -qE '^micold-(orchestrator|daemon)\b' "$ROOT/crates/micold-e2e/Cargo.toml"; then
  failures=$((failures + 1)); echo "FAIL micold-e2e depends on a crate above the daemon"
fi
real="$(new_repo)"; cp -R "$ROOT/crates" "$real/"; cp "$ATTRS" "$real/.gitattributes"
git -C "$real" add -A; git -C "$real" commit -qm crates
# real_plan <name> <expr> <changed-path>: change one real source and plan it.
real_plan() {
  local out
  [ -f "$real/$3" ] || { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL %s: no %s\n' "$1" "$3"; return; }
  echo >>"$real/$3"; git -C "$real" commit -qam change
  out="$(cd "$real" && CI_PLAN_METADATA="$work/real.json" "$PLAN" HEAD~1 HEAD 2>/dev/null)"
  check "$1" "$2" "$out"
}
real_plan "an orchestrator source runs the daemon tests that read it" '.full == false and (.rust.crates | index("micold-daemon") != null)' \
  crates/micold-orchestrator/src/lib.rs
real_plan "a daemon source runs the core tests that read it" '.full == false and (.rust.crates | index("micold-core") != null)' \
  crates/micold-daemon/src/platform/catalog.rs
# A rename selects the crate it left. A mixed known and unknown diff is full.
d="$(new_repo)"; mkdir -p "$d/crates/tool/src" "$d/crates/core/src"; echo "fn a() {}" >"$d/crates/tool/src/lib.rs"
git -C "$d" add -A; git -C "$d" commit -qm tool
git -C "$d" mv crates/tool/src/lib.rs crates/core/src/lib.rs; git -C "$d" commit -qm mv
out="$(cd "$d" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD~1 HEAD 2>/dev/null)"
check "rename selects both crates" '.rust.crates == ["core","daemon","e2e","tool"]' "$out"
plan "known plus unknown path" '.full and (.reason | startswith("unknown path"))' crates/tool/src/lib.rs mystery/x
plan "path with a space" '.rust.crates == ["tool"]' "crates/tool/src/a b.rs"
# Documentation only.
plan "docs only" '.docs_only and (.full | not) and .rust.crates == [] and .shell == [] and (.e2e.images | not) and .e2e.kube == []' docs/a.md
# Gates by attribute.
plan "kube path" '.kube and (.full | not)' deploy/helm/Chart.yaml
plan "the daemon image's Containerfile" '(.full | not) and (.e2e.prod | not) and (.kube | not)' packaging/sandbox/Containerfile
# #2826: the e2e plan of a pull request is what scripts/ci/ci-e2e-map.txt gives the changed paths, in Chromium alone.
plan "chart: the two kind jobs with the seeded breakages, prod, policy, local" '.e2e.images and .e2e.kube == ["core","provisioning"] and .e2e.breakage and .e2e.prod
  and .e2e.policy and .e2e.local and (.e2e.compose | not) and .e2e.browsers == ["chromium"] and (.e2e.full | not)' deploy/helm/Chart.yaml
plan "compose example: only compose" '.e2e.compose and (.e2e.prod | not) and .e2e.kube == [] and .e2e.images' deploy/examples/compose.yaml
plan "a kube path no line names selects every kind job" '.e2e.kube == ["core","provisioning"] and .e2e.breakage and .e2e.prod and .e2e.policy and .e2e.compose and .e2e.local' scripts/checks/chart-check.sh
plan "the own-image check selects no kind job but the core shard" '.e2e.kube == ["core"] and (.e2e.prod or .e2e.policy or .e2e.compose or .e2e.local | not)' scripts/checks/check-guide-own-image.sh
plan "an auth suite change runs its tests of both sets" '.e2e.kube == ["core","auth2"] and (.e2e.breakage | not) and (.e2e.prod | not) and .e2e.images' crates/micold-e2e/tests/auth/new.rs
# full_legs <suite>: the shards of the full set that run it, as a JSON array; #2996: a suite can be split over two of them.
full_legs() { jq -c --arg s "$1" '[.["kube-e2e"][] | select(.set != "pr" and (.suites | split(",") | index($s))) | .shard] | if . == [] then ["none"] else . end' "$ROOT/scripts/ci/ci-kube-shards.json"; }
# #2850: a pull request that changes a full-set test, its harness or its helpers runs that test: the shards of the full set of its suite.
while IFS=$'\t' read -r suite path; do
  legs="$(full_legs "$suite")"
  harness=(scripts/e2e/e2e-kind.sh scripts/e2e/e2e-kind-common.sh scripts/lib/kind-checks.sh)
  # The sign-in release is what the auth tests reinstall.
  [ "$suite" != auth ] || harness+=(scripts/e2e/e2e-signin-release.sh)
  for f in "$path" "${harness[@]}"; do
    [ -f "$ROOT/$f" ] || { echo "FAIL  $f does not exist"; failures=$((failures + 1)); }
    plan "$f runs the full-set shard of $suite" "$legs - .e2e.kube == []" "$f"
  done
done < <(awk -F'|' '$1 == "full" && $2 !~ /\.sh$/ { split($3, m, "::"); print $2 "\tcrates/micold-e2e/tests/" $2 "/" m[1] ".rs" }' "$ROOT/scripts/ci/ci-kind-checks.txt" | sort -u)
# #2943: a change to a cluster-free twin of a full-set check runs the shard of the original, too (#2883 broke
# queue::the_coordinator_starts_queued_tasks_and_hears_when_capacity_frees on main with a change to its twin alone).
plan "a twin change runs the original's shard (#2943)" '.e2e.kube | index("tokens2") != null' crates/micold-orchestrator/tests/orchestrator/queue.rs
while IFS=$'\t' read -r suite twin; do
  case "$suite" in
    *.sh)
      key="$(sed 's/e2e-kind-//; s/\.sh$//' <<<"$suite")"
      legs="$(jq -c --arg k "$key" '[[."kube-e2e"[] | select(.[$k] == "1" and .set != "pr") | .shard][0] // "none"]' "$ROOT/scripts/ci/ci-kube-shards.json")"
      ;;
    *) legs="$(full_legs "$suite")" ;;
  esac
  [ -f "$ROOT/$twin" ] || { echo "FAIL  $twin does not exist"; failures=$((failures + 1)); }
  plan "the twin $twin runs $legs, the shard of $suite (#2943)" "$legs - .e2e.kube == []" "$twin"
done < <(awk -F'|' '$1 == "full" { n = split($4, twins, " "); for (i = 1; i <= n; i++) { sub(/::.*/, "", twins[i]); print $2 "\t" twins[i] } }' "$ROOT/scripts/ci/ci-kind-checks.txt" | sort -u)
# What the sign-in releases are installed from.
for f in deploy/e2e/fake-idp/values.yaml deploy/environments/e2e/{micold,auth,signin}.yaml crates/micold-e2e/src/{bin/micold-fake-idp,trackers/fake_github}.rs; do
  [ -f "$ROOT/$f" ] || { echo "FAIL  $f does not exist"; failures=$((failures + 1)); }
  plan "$f runs the sign-in tests of both sets (#2850)" '(.e2e.kube | index("core") != null and index("auth2") != null)' "$f"
done
plan "a tokens suite change runs its tests of both sets" '.e2e.kube == ["core","tokens2"]' crates/micold-e2e/tests/tokens/flow.rs
for f in crates/micold-e2e/src/trackers/{fake_github,fake_jira,fake_upstream}.rs; do
  [ -f "$ROOT/$f" ] || { echo "FAIL  $f does not exist"; failures=$((failures + 1)); }
  plan "$f runs the tokens tests of both sets (#2851)" '(.e2e.kube | index("core") != null and index("tokens2") != null)' "$f"
done
plan "a restart suite change runs pod recovery (#2621) and the breakages it catches" '.e2e.kube == ["core"] and .e2e.breakage' crates/micold-e2e/tests/restart/pod_recovery.rs
plan "a coordinator suite change runs its tests of both sets" '.e2e.kube == ["core","tokens2"]' crates/micold-e2e/tests/coordinator/board.rs
plan "a listener change runs the pull request steps alone (#2852)" '.e2e.kube == ["provisioning"] and (.e2e.breakage | not)' crates/micold-orchestrator/src/fleet/listener/x.rs
plan "the listener script runs both parts of the full set too (#2830)" '.e2e.kube == ["provisioning","listener","listener2"]' scripts/e2e/e2e-kind-listener.sh
plan "sign-in source runs one kind job (#2850)" '.e2e.kube == ["core"]' crates/micold-core/src/access/auth.rs
plan "daemon source with no owner floors at core" '.e2e.kube == ["core"] and (.e2e.breakage | not) and (.e2e.prod | not)' crates/micold-daemon/src/platform/idle.rs
plan "two suites add up" '.e2e.kube == ["core","auth2","tokens2"]' crates/micold-e2e/tests/auth/new.rs crates/micold-e2e/tests/coordinator/board.rs
# Orchestrator sources the pull request steps of the `provisioning` shard exercise, besides the `core` suites (#2852).
for f in crates/micold-core/src/{fleet/provisioning/mod.rs,coordination/briefing.rs} \
  crates/micold-orchestrator/src/{coordination/{coordinator_runtime,area_backups,coordinator_runtime_store},fleet/provisioned_store}.rs \
  crates/micold-daemon/src/{fleet/orchestrator_link/area_backup,coordination/state_area}.rs; do
  [ -f "$ROOT/$f" ] || { echo "FAIL  $f does not exist"; failures=$((failures + 1)); }
  plan "$f runs both pull request shards (#2852)" '.e2e.kube == ["core","provisioning"] and (.e2e.breakage | not) and (.e2e.prod | not)' "$f"
done
# Each kind config has one reader (#2852): e2e-kind.sh and e2e-kind-policy.sh.
plan "deploy/kind/e2e.yaml runs the shards of e2e-kind.sh, not local or prod" '.e2e.kube == ["core","provisioning","auth2","tokens2","listener","listener2","coordinator","workers","workers2"]
  and (.e2e.local | not) and (.e2e.prod | not) and (.e2e.policy | not)' deploy/kind/e2e.yaml
plan "deploy/kind/policy.yaml runs the policy job alone" '.e2e.policy and .e2e.kube == [] and (.e2e.local | not) and (.e2e.prod | not)' deploy/kind/policy.yaml
# #2852: a pull request that selects everything but changes no full-set test, and nothing that runs one, starts two kind jobs for
# the orchestrator: a path for each line of the map that names no shard of the full set, all in one change (a CI file is a full run by its own rule).
full_shards="$(jq -r '."kube-e2e"[] | select(.set != "pr") | .shard' "$ROOT/scripts/ci/ci-kube-shards.json" | paste -sd'|')"
mapfile -t plain < <(grep -vE '^(#|$)' "$ROOT/scripts/ci/ci-e2e-map.txt" | grep -vE "[|,]($full_shards)(,|\$)" | grep -vE '^(/|\.github/)' | sed 's/|.*//; s/\*/x/g')
plan "everything selected, no full-set test changed: two kind jobs for the orchestrator (#2852)" '.e2e.kube == ["core","provisioning"] and .e2e.breakage and .e2e.prod and .e2e.policy
  and .e2e.compose and .e2e.local and (.e2e.full | not)' "${plain[@]}"
# Only a test, a helper of one, or the scripts and values that run it may select a shard of the full set.
cases=$((cases + 1))
stray="$(grep -vE '^(#|$)' "$ROOT/scripts/ci/ci-e2e-map.txt" | grep -E "[|,]($full_shards)(,|\$)" | grep -vE '^(crates/micold-e2e/|deploy/e2e/|deploy/environments/e2e/|deploy/helmfile\.yaml\.gotmpl\||deploy/hooks/|deploy/kind/e2e\.yaml\||scripts/)' || true)"
if [ -n "$stray" ]; then echo "FAIL  product code selects a shard of the full set: $stray"; failures=$((failures + 1)); fi
# A script with steps declared for the full set runs them when it changes.
while read -r script key; do
  leg="$(jq -r --arg k "$key" '[."kube-e2e"[] | select(.[$k] == "1" and .set != "pr") | .shard][0] // "none"' "$ROOT/scripts/ci/ci-kube-shards.json")"
  plan "scripts/e2e/$script runs its full-set steps (#2852)" ".e2e.kube | index(\"$leg\") != null" "scripts/e2e/$script"
done <<<"e2e-kind-listener.sh listener
e2e-kind-coordinator.sh coordinator
e2e-kind-units.sh units"
ENVV="CI_PLAN_E2E_FULL=1" plan "the run-e2e label selects every e2e target" '.e2e.full and .e2e.browsers == ["chromium","firefox","webkit"] and .e2e.breakage and (.e2e.kube | length) == 9 and (.full | not)' crates/micold-daemon/src/platform/idle.rs
# #3369: a push to main runs the e2e jobs its paths need, in all three browsers, with the chart breakages on: the release gate
# reads a green `core` shard as a whole one, and a job the push leaves out is missing there, so it dispatches a full run.
ENVV="EVENT=push" plan "a push to main that needs no e2e job selects none (#3369)" '(.e2e.full | not) and (.e2e.images | not) and .e2e.kube == []' crates/tool/src/lib.rs
ENVV="EVENT=push" plan "a push to main plans e2e by path, in every browser (#3369)" '(.e2e.full | not) and .e2e.images and .e2e.kube == ["core"] and .e2e.breakage
  and (.e2e.prod or .e2e.policy or .e2e.compose or .e2e.local | not) and .e2e.browsers == ["chromium","firefox","webkit"]' crates/micold-e2e/tests/ui/a.rs
ENVV="EVENT=push CI_PLAN_E2E_FULL=1" plan "a push with the run-e2e switch selects every e2e target" '.e2e.full' crates/tool/src/lib.rs
# #2845: a map line naming a target no job has would select nothing: the plan is full instead. An unreadable shard list too.
broken="$work/broken-scripts"; cp -r "$ROOT/scripts" "$broken"
echo 'crates/tool/*|listener3' >>"$broken/ci/ci-e2e-map.txt"
PLAN_REAL="$PLAN"; PLAN="$broken/ci/ci-plan.sh"
plan "a target no kind job has selects everything" '.full and (.reason | contains("listener3")) and .e2e.full' crates/tool/src/lib.rs
cp "$ROOT/scripts/ci/ci-e2e-map.txt" "$broken/ci/"; echo '{' >"$broken/ci/ci-kube-shards.json"
plan "an unreadable shard list selects everything" '.full and .e2e.full' crates/tool/src/lib.rs
PLAN="$PLAN_REAL"
# Workflow change, and unknown path: full.
plan "workflow change" '.full and .reason != "" and .rust.crates == ["core","daemon","e2e","tool"]' .github/workflows/ci.yml
plan "unknown path" '.full and (.reason | startswith("unknown path"))' mystery/new.bin
# Events and ci:full.
# #2578: a push to main plans its range like a pull request; only other events are full.
ENVV="EVENT=push" plan "push plans a leaf crate" '(.full | not) and .rust.crates == ["tool"] and .client.jest == []' crates/tool/src/lib.rs
ENVV="EVENT=push" plan "push plans docs only" '.docs_only and (.full | not)' docs/a.md
ENVV="EVENT=push" plan "push plans the client" '(.full | not) and .rust.crates == [] and .client.jest == ["apps/client/src/a.ts"]' apps/client/src/a.ts
# #2850: the release gate reuses these runs, so their web client jobs never run a part of the specs.
for f in apps/client/tests/a.test.ts apps/client/e2e/x.spec.ts; do
  ENVV="EVENT=push" plan "a push that runs the web client runs every spec: $f" '.client.e2e == ["*"]' "$f"
done
ENVV="EVENT=push" plan "a push that leaves the web client runs no spec" '.client.e2e == []' crates/tool/src/lib.rs
ENVV="EVENT=push" plan "push plans a script's suite" '(.full | not) and .shell == ["alpha.test.sh"]' scripts/alpha.sh
ENVV="EVENT=push" plan "push of a workflow is full" '.full and (.reason | startswith("CI configuration"))' .github/workflows/ci.yml
for f in scripts/ci/ci-plan.sh scripts/ci/ci-plan-select.sh scripts/ci/ci-main-base.sh scripts/ci/classify-change.sh scripts/ci/ci-complete-verdict.sh scripts/ci/ci-kube-shards.json scripts/ci/ci-test-select.py; do
  ENVV="EVENT=push" plan "push of $f is full" '.full and (.reason | startswith("CI plan changed")) and .shell == ["alpha.test.sh","beta.test.sh","lib.test.sh"]' "$f"
done
# #3205: the list of kind checks decides what the kind jobs run and nothing else: every one of their shards, not the full plan.
plan "a ci-kind-checks.txt change runs every kind shard, not the full plan" '(.full | not) and (.e2e.full | not) and (.e2e.kube | length) == 9 and .e2e.breakage
  and (.e2e.prod or .e2e.local or .e2e.policy or .e2e.compose | not) and .e2e.browsers == ["chromium"] and (.shell | length) == 3' scripts/ci/ci-kind-checks.txt
ENVV="EVENT=push" plan "push of an unknown path is full" '.full' mystery/new.bin
ENVV="EVENT=push FORCE_FULL_CI=true" plan "push forced by ci:full is full" '.full' crates/tool/src/lib.rs
# #3131: a merge group (the merge queue) is planned by path like a pull request: not everything, not nothing.
ENVV="EVENT=merge_group" plan "merge_group plans a leaf crate" '(.full | not) and .rust.crates == ["tool"] and .client.jest == [] and (.e2e.full | not)' crates/tool/src/lib.rs
ENVV="EVENT=merge_group" plan "merge_group plans docs only" '.docs_only and (.full | not)' docs/a.md
ENVV="EVENT=merge_group" plan "merge_group of a workflow is full" '.full' .github/workflows/ci.yml
for e in workflow_dispatch release; do
  ENVV="EVENT=$e" plan "$e runs everything" '.full and .client.jest == ["*"] and .rust.crates == ["core","daemon","e2e","tool"]' crates/tool/src/lib.rs
done
ENVV="EVENT=schedule" plan "schedule runs everything" '.full' docs/a.md
ENVV="FORCE_FULL_CI=true" plan "ci:full forces full" '.full and .rust.run_mutants' docs/a.md

# Unreadable and empty diffs.
d="$(new_repo)"
out="$(cd "$d" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD HEAD 2>/dev/null)"
check "empty diff" '.full and .reason == "empty diff"' "$out"
out="$(cd "$d" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" no-such-ref HEAD 2>/dev/null)"
check "unreadable diff (bad base)" '.full and .reason == "base ref unavailable"' "$out"
out="$(cd "$d" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD no-such-ref 2>/dev/null)"
check "unreadable diff (bad head)" '.full' "$out"
# A push whose base is missing, all zeroes or not an ancestor is full (the fail-safe of #2578).
d="$(new_repo)"; echo x >"$d/crates-x.txt"; git -C "$d" add -A; git -C "$d" commit -qm c2
for b in "0000000000000000000000000000000000000000" "" "1111111111111111111111111111111111111111"; do
  out="$(cd "$d" && EVENT=push CI_PLAN_METADATA="$work/metadata.json" "$PLAN" "$b" HEAD 2>/dev/null)"
  check "push with base '${b:0:6}' is full" '.full' "$out"
done
# A push planned over a range of skipped commits covers every one of them (#2577 skips commits).
d="$(new_repo)"
mkdir -p "$d/crates/tool/src" "$d/crates/core/src" "$d/docs"
echo a >"$d/crates/core/src/lib.rs"; git -C "$d" add -A; git -C "$d" commit -qm skipped
echo b >"$d/crates/tool/src/lib.rs"; git -C "$d" add -A; git -C "$d" commit -qm skipped2
echo c >"$d/docs/a.md"; git -C "$d" add -A; git -C "$d" commit -qm last
out="$(cd "$d" && EVENT=push CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD~3 HEAD 2>/dev/null)"
check "push range covers the skipped commits" '(.full | not) and (.docs_only | not) and .rust.crates == ["core","daemon","e2e","tool"]' "$out"
out="$(cd "$d" && EVENT=push CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD~1 HEAD 2>/dev/null)"
check "the last commit alone would miss them" '.docs_only' "$out"
# Metadata missing or garbage: full, with a crate list that cannot be wrong.
out="$(cd "$d" && CI_PLAN_METADATA="$work/none.json" "$PLAN" HEAD HEAD 2>/dev/null)"
check "metadata unreadable" '.full and .rust.crates == ["*"]' "$out"
echo '{' >"$work/bad.json"
out="$(cd "$d" && CI_PLAN_METADATA="$work/bad.json" "$PLAN" HEAD HEAD 2>/dev/null)"
check "metadata garbage" '.full and .rust.crates == ["*"]' "$out"
# Outside a repository.
out="$(cd "$work" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" a b 2>/dev/null)"
check "not a repository" '.full' "$out"

printf '%s case(s), %s failure(s)\n' "$cases" "$failures"
[ "$failures" -eq 0 ]
