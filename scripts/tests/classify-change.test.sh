#!/usr/bin/env bash
# Drives `scripts/ci/classify-change.sh` over crafted diffs (feature 023).
#
# Every case builds its own throwaway repository in a temp dir and deletes it afterwards, so the
# suite touches nothing real and cases cannot leak into one another. The `.gitattributes` under
# test is copied from this repository, so a change to the declaration is exercised here too.
#
# The contract these cases come from: specs/023-docs-only-ci-skip/contracts/classify-change.md.
#
# The one invariant worth stating out loud: **every failure path must land on `docs_only=false`.**
# There is no input for which "something went wrong" means "skip the build".

set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
CLASSIFY="$ROOT/scripts/ci/classify-change.sh"
ATTRS="$ROOT/.gitattributes"

failures=0
cases=0

# Build a fresh repository and echo its path.
new_repo() {
  local dir
  dir="$(mktemp -d)"
  git -C "$dir" init -q
  git -C "$dir" config user.email t@example.com
  git -C "$dir" config user.name t
  git -C "$dir" config commit.gpgsign false
  cp "$ATTRS" "$dir/.gitattributes"
  mkdir -p "$dir/docs" "$dir/specs" "$dir/crates/micold-core/src" "$dir/.github/workflows"
  printf 'seed\n' > "$dir/seed.txt"
  git -C "$dir" add -A
  git -C "$dir" commit -qm seed
  echo "$dir"
}

commit_in() {
  local dir="$1" msg="$2"
  git -C "$dir" add -A
  git -C "$dir" commit -qm "$msg"
}

# run <name> <want_docs_only> <want_reason_substring|-> <dir> <base> <head> [env assignments...]
run() {
  local name="$1" want="$2" want_reason="$3" dir="$4" base="$5" head="$6"
  shift 6
  cases=$((cases + 1))

  local out got_docs got_reason
  out="$(cd "$dir" && env "$@" "$CLASSIFY" "$base" "$head" 2>/dev/null)"
  got_docs="$(printf '%s\n' "$out" | sed -n 's/^docs_only=//p')"
  got_reason="$(printf '%s\n' "$out" | sed -n 's/^reason=//p')"

  if [ "$got_docs" != "$want" ]; then
    printf 'FAIL  %-46s want docs_only=%-5s got=%s\n' "$name" "$want" "${got_docs:-<none>}"
    failures=$((failures + 1))
    return
  fi
  if [ "$want_reason" != "-" ] && ! printf '%s' "$got_reason" | grep -qF -- "$want_reason"; then
    printf 'FAIL  %-46s want reason ~ %-22s got=%s\n' "$name" "$want_reason" "${got_reason:-<none>}"
    failures=$((failures + 1))
    return
  fi
  printf 'ok    %-46s docs_only=%-5s %s\n' "$name" "$got_docs" "$got_reason"
}

# run_gate <output> <name> <want> <dir> <base> <head> [env assignments...]
# The path-gate outputs (#952, #954): does the change touch a path declared `micold-packaging` /
# `micold-daemon-runtime`? Unlike `docs_only`, every failure path must land on `true` here too -- a
# lost verdict runs the slow job.
run_gate() {
  local key="$1" name="$2" want="$3" dir="$4" base="$5" head="$6"
  shift 6
  cases=$((cases + 1))

  local got
  got="$(cd "$dir" && env "$@" "$CLASSIFY" "$base" "$head" 2>/dev/null | sed -n "s/^$key=//p")"
  if [ "$got" != "$want" ]; then
    printf 'FAIL  %-46s want %s=%-5s got=%s\n' "$name" "$key" "$want" "${got:-<none>}"
    failures=$((failures + 1))
    return
  fi
  printf 'ok    %-46s %s=%s\n' "$name" "$key" "$got"
}
run_pkg() { run_gate packaging "$@"; }
run_dr() { run_gate daemon_runtime "$@"; }
run_kube() { run_gate kube_paths "$@"; }
run_client() { run_gate client "$@"; }
run_rust() { run_gate rust "$@"; }

# --- documentation-only ------------------------------------------------------------------------

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run "only docs/" true "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
mkdir -p "$d/specs/001-x"; printf 'a\n' > "$d/specs/001-x/spec.md"; commit_in "$d" specs
run "only specs/" true "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/README.md"; commit_in "$d" readme
run "README.md alone" true "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
# Nothing compiles the changelog in since the desktop app's "what's new" view went (#2491).
printf 'a\n' > "$d/CHANGELOG.md"; commit_in "$d" changelog
run "CHANGELOG.md alone" true "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
mkdir -p "$d/.specify/memory" "$d/.specify/templates" "$d/.claude/skills/x"
printf 'a\n' > "$d/.specify/memory/constitution.md"; printf 'a\n' > "$d/.specify/templates/plan-template.md"
printf 'a\n' > "$d/.claude/skills/x/SKILL.md"; commit_in "$d" specify-prose
run ".specify memory + templates + skills only" true "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
mkdir -p "$d/.specify/memory" "$d/.specify/scripts/bash"
printf 'a\n' > "$d/.specify/memory/constitution.md"; printf 'a\n' > "$d/.specify/scripts/bash/common.sh"
commit_in "$d" specify-script
run ".specify prose plus a .specify script" false "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
mkdir -p "$d/.specify"; printf '{}\n' > "$d/.specify/feature.json"; commit_in "$d" specify-config
run ".specify config alone" false "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/docs/gone.md"; commit_in "$d" add
git -C "$d" rm -q "docs/gone.md"; commit_in "$d" delete
run "deleted documentation file" true "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/docs/a page with spaces.md"; commit_in "$d" spaced
run "documentation path containing spaces" true "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
run "empty diff (base == head)" true "no files changed" "$d" HEAD HEAD
rm -rf "$d"

# --- code-affecting ----------------------------------------------------------------------------


d="$(new_repo)"
printf 'fn a() {}\n' > "$d/crates/micold-core/src/a.rs"
for i in $(seq 1 20); do printf 'x\n' > "$d/docs/p$i.md"; done
commit_in "$d" mixed
run "one .rs plus twenty documentation files" false "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'x\n' > "$d/docs/first.md"; commit_in "$d" docs-first
printf 'fn a() {}\n' > "$d/crates/micold-core/src/a.rs"; commit_in "$d" code-second
run "documentation commit then code commit" false "-" "$d" HEAD~2 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'fn a() {}\n' > "$d/crates/micold-core/src/a.rs"; commit_in "$d" code-first
printf 'x\n' > "$d/docs/second.md"; commit_in "$d" docs-second
run "code commit then documentation commit" false "-" "$d" HEAD~2 HEAD
rm -rf "$d"

d="$(new_repo)"
printf '# just a comment\n' > "$d/.github/workflows/ci.yml"; commit_in "$d" wf
run "comment-only change to a workflow" false "-" "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'fn a() {}\n' > "$d/crates/micold-core/src/a.rs"; commit_in "$d" add-src
git -C "$d" rm -q "crates/micold-core/src/a.rs"; commit_in "$d" del-src
run "deleted source file" false "-" "$d" HEAD~1 HEAD
rm -rf "$d"

# --- failure paths all land on code-affecting ---------------------------------------------------

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run "unresolvable base ref" false "base ref unavailable" "$d" origin/nope HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run "all-zero base (new branch push)" false "base ref unavailable" "$d" \
  0000000000000000000000000000000000000000 HEAD
rm -rf "$d"

# --- escape hatch -------------------------------------------------------------------------------

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run "FORCE_FULL_CI over a documentation-only diff" false "forced by full-ci label" \
  "$d" HEAD~1 HEAD FORCE_FULL_CI=1
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run "FORCE_FULL_CI=false does not force" true "-" "$d" HEAD~1 HEAD FORCE_FULL_CI=false
rm -rf "$d"

# --- packaging paths (#952) ---------------------------------------------------------------------

pkg_case() { # <name> <want> <path>
  local d
  d="$(new_repo)"
  mkdir -p "$d/$(dirname "$3")"; printf 'a\n' > "$d/$3"; commit_in "$d" pkg
  run_pkg "$1" "$2" "$d" HEAD~1 HEAD
  rm -rf "$d"
}
pkg_case "packaging file"                   true  packaging/basic/Containerfile
pkg_case "workspace Cargo.toml"             true  Cargo.toml
pkg_case "Cargo.lock"                       true  Cargo.lock
pkg_case "release.yml"                      true  .github/workflows/release.yml
pkg_case "LICENSE"                          true  LICENSE
pkg_case "remote-daemon-bundle.sh"          true  scripts/dev/remote-daemon-bundle.sh
pkg_case "build-lock.sh"                    true  scripts/dev/build-lock.sh
pkg_case "rust-toolchain.toml"              true  rust-toolchain.toml
pkg_case ".cargo/config.toml"               true  .cargo/config.toml
pkg_case "Rust source only"                 false crates/micold-core/src/a.rs
pkg_case "crate Cargo.toml only"            false crates/micold-core/Cargo.toml
pkg_case "documentation only"               false docs/page.md
pkg_case "ci.yml only"                      false .github/workflows/ci.yml

d="$(new_repo)"
mkdir -p "$d/packaging"; printf 'a\n' > "$d/packaging/x"; printf 'fn a() {}\n' > "$d/crates/micold-core/src/a.rs"
commit_in "$d" mixed
run_pkg "packaging among code" true "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run_pkg "unresolvable base ref" true "$d" origin/nope HEAD
run_pkg "all-zero base" true "$d" 0000000000000000000000000000000000000000 HEAD
run_pkg "FORCE_FULL_CI over docs" true "$d" HEAD~1 HEAD FORCE_FULL_CI=1
run_pkg "FORCE_FULL_CI=false over docs" false "$d" HEAD~1 HEAD FORCE_FULL_CI=false
rm -rf "$d"

d="$(new_repo)"
run_pkg "empty diff" false "$d" HEAD HEAD
rm -rf "$d"

# --- daemon-runtime paths (#954) ----------------------------------------------------------------

dr_case() { # <name> <want> <path>
  local d
  d="$(new_repo)"
  mkdir -p "$d/$(dirname "$3")"; printf 'a\n' > "$d/$3"; commit_in "$d" dr
  run_dr "$1" "$2" "$d" HEAD~1 HEAD
  rm -rf "$d"
}
dr_case "daemon source"                  true  crates/micold-daemon/src/a.rs
dr_case "daemon test"                    true  crates/micold-daemon/tests/sandbox_real_x.rs
dr_case "daemon Cargo.toml"              true  crates/micold-daemon/Cargo.toml
dr_case "core source"                    true  crates/micold-core/src/a.rs
dr_case "core basic image source"        true  crates/micold-core/src/fleet/basic_image.rs
dr_case "core test"                      true  crates/micold-core/tests/sandbox_real_x.rs
dr_case "workspace Cargo.toml"           true  Cargo.toml
dr_case "Cargo.lock"                     true  Cargo.lock
dr_case "rust-toolchain.toml"            true  rust-toolchain.toml
dr_case ".cargo/config.toml"             true  .cargo/config.toml
dr_case "sandbox Containerfile"          true  packaging/sandbox/Containerfile
dr_case "basic image entrypoint"         true  packaging/basic/entrypoint.sh
dr_case "basic-image-hash.sh"            true  scripts/basic-image-hash.sh
dr_case "ci.yml itself"                  true  .github/workflows/ci.yml
dr_case "client shell source"            false crates/micold-client/src/shell/daemons.rs
dr_case "client UI source"               false crates/micold-client/src/ui/a.rs
dr_case "client feature source"          false crates/micold-client/src/features/a.rs
dr_case "client Cargo.toml"              false crates/micold-e2e/Cargo.toml
dr_case "documentation only"             false docs/page.md
dr_case "release.yml"                    false .github/workflows/release.yml

d="$(new_repo)"
mkdir -p "$d/crates/micold-daemon/src" "$d/crates/micold-client/src/ui"
printf 'a\n' > "$d/crates/micold-daemon/src/x.rs"; printf 'fn a() {}\n' > "$d/crates/micold-client/src/ui/a.rs"
commit_in "$d" mixed
run_dr "daemon among UI" true "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run_dr "unresolvable base ref" true "$d" origin/nope HEAD
run_dr "all-zero base" true "$d" 0000000000000000000000000000000000000000 HEAD
run_dr "FORCE_FULL_CI over docs" true "$d" HEAD~1 HEAD FORCE_FULL_CI=1
run_dr "FORCE_FULL_CI=false over docs" false "$d" HEAD~1 HEAD FORCE_FULL_CI=false
rm -rf "$d"

d="$(new_repo)"
run_dr "empty diff" false "$d" HEAD HEAD
rm -rf "$d"

# --- kube paths (#1981) --------------------------------------------------------------------------

kube_case() { # <name> <want> <path>
  local d
  d="$(new_repo)"
  mkdir -p "$d/$(dirname "$3")"; printf 'a\n' > "$d/$3"; commit_in "$d" kube
  run_kube "$1" "$2" "$d" HEAD~1 HEAD
  rm -rf "$d"
}
kube_case "chart template"               true  deploy/helm/micold/templates/deployment.yaml
kube_case "chart values"                 true  deploy/helm/micold/values.yaml
kube_case "orchestrator Dockerfile"      true  packaging/orchestrator/Dockerfile
kube_case "kind harness"                 true  scripts/e2e/e2e-kind.sh
kube_case "pinned kube tools"            true  scripts/dev/install-kube-tools.sh
kube_case "chart check"                  true  scripts/checks/chart-check.sh
kube_case "chart conformance test"       true  scripts/tests/chart-conformance.test.sh
kube_case "e2e crate source"             true  crates/micold-e2e/src/lib.rs
kube_case "e2e crate test"               true  crates/micold-e2e/tests/link/main.rs
kube_case "chart check test"             true  scripts/tests/chart-check.test.sh
kube_case "pinned tools test"            true  scripts/tests/install-kube-tools.test.sh
kube_case "daemon source (image input)"  true  crates/micold-daemon/src/a.rs
kube_case "core source (image input)"    true  crates/micold-core/src/a.rs
kube_case "Cargo.lock (image input)"     true  Cargo.lock
kube_case ".dockerignore"                true  .dockerignore
kube_case "CHANGELOG.md (nothing embeds it)" false CHANGELOG.md
kube_case "member manifest"              true  crates/micold-e2e/Cargo.toml
kube_case "ci.yml itself"                true  .github/workflows/ci.yml
# The local kind stack (#2071): every PR touching its chart, scripts or their tests runs the local shard of kube-prod-e2e.
kube_case "local chart values"           true  deploy/environments/local/micold.yaml
kube_case "helmfile"                     true  deploy/helmfile.yaml.gotmpl
kube_case "helmfile hook"                true  deploy/hooks/crds.sh
kube_case "test fake"                    true  deploy/e2e/fake-idp/values.yaml
kube_case "kind node config"             true  deploy/kind/local.yaml
kube_case "local-stack entry"            true  scripts/local-stack/local-stack.sh
kube_case "local-stack kind mode"        true  scripts/local-stack/local-stack-kind.sh
kube_case "local-stack local shard"      true  scripts/e2e/e2e-kind-local.sh
kube_case "e2e inventory registry"       true  scripts/e2e/e2e-inventory.txt
kube_case "local-stack probe"            true  scripts/local-stack/local-stack-probe.sh
kube_case "local-stack session probe"    true  scripts/local-stack/local-stack-session-probe.sh
kube_case "chart-local test"             true  scripts/tests/chart-local.test.sh
kube_case "local-stack kind test"        true  scripts/tests/local-stack-kind.test.sh
kube_case "local-stack tools test"       true  scripts/tests/local-stack-tools.test.sh
kube_case "local-stack docs test"        true  scripts/tests/local-stack-docs.test.sh
kube_case "client UI source"             false crates/micold-client/src/ui/a.rs
kube_case "other deploy file"            false deploy/README.md
kube_case "other script"                 false scripts/test-kube.sh
kube_case "documentation only"           false docs/page.md

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run_kube "unresolvable base ref" true "$d" origin/nope HEAD
run_kube "all-zero base" true "$d" 0000000000000000000000000000000000000000 HEAD
run_kube "FORCE_FULL_CI over docs" true "$d" HEAD~1 HEAD FORCE_FULL_CI=1
rm -rf "$d"

d="$(new_repo)"
run_kube "empty diff" false "$d" HEAD HEAD

# --- client paths (#1735) ----------------------------------------------------------------------
# `micold-client` marks the TypeScript web client and its pnpm workspace files; the `client` job of
# ci.yml runs only for a change that touches them. Every failure path lands on `true`.

client_case() { # <name> <want> <path>
  local d
  d="$(new_repo)"
  mkdir -p "$d/$(dirname "$3")"; printf 'a\n' > "$d/$3"; commit_in "$d" client
  run_client "$1" "$2" "$d" HEAD~1 HEAD
  rm -rf "$d"
}
client_case "client source"              true  apps/client/src/a.ts
client_case "client route"               true  apps/client/app/index.tsx
client_case "client test"                true  apps/client/tests/a.test.ts
client_case "protocol package"           true  packages/protocol/src/index.ts
client_case "pnpm lockfile"              true  pnpm-lock.yaml
client_case "pnpm workspace"             true  pnpm-workspace.yaml
client_case "root package.json"          true  package.json
client_case "Rust source"                false crates/micold-core/src/a.rs
client_case "documentation only"         false docs/page.md
client_case "release.yml"                false .github/workflows/release.yml

d="$(new_repo)"
mkdir -p "$d/apps/client/src"
printf 'a\n' > "$d/apps/client/src/a.ts"; printf 'fn a() {}\n' > "$d/crates/micold-core/src/a.rs"
commit_in "$d" mixed
run_client "client among Rust" true "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
run_client "unresolvable base ref" true "$d" origin/nope HEAD
run_client "all-zero base" true "$d" 0000000000000000000000000000000000000000 HEAD
run_client "FORCE_FULL_CI over docs" true "$d" HEAD~1 HEAD FORCE_FULL_CI=1
run_client "FORCE_FULL_CI=false over docs" false "$d" HEAD~1 HEAD FORCE_FULL_CI=false
rm -rf "$d"

d="$(new_repo)"
run_client "empty diff" false "$d" HEAD HEAD
rm -rf "$d"

# --- rust paths (#2382) --------------------------------------------------------------------------
# `micold-rust` marks every path that can change the Rust build, lint or tests; a change touching
# none of them (a client-only or docs-only change) leaves `rust=false`. Every failure path lands on
# `true`, so a lost verdict runs the Rust jobs.

rust_case() { # <name> <want> <path>
  local d
  d="$(new_repo)"
  mkdir -p "$d/$(dirname "$3")"; printf '# a\n' >> "$d/$3"; commit_in "$d" rust
  run_rust "$1" "$2" "$d" HEAD~1 HEAD
  rm -rf "$d"
}
rust_case "client-only source"           false apps/client/src/a.ts
rust_case "client-only test"             false apps/client/tests/a.test.ts
rust_case "pnpm lockfile only"           false pnpm-lock.yaml
rust_case "documentation only"           false docs/page.md
rust_case "spec only"                    false specs/001-x/spec.md
rust_case "README.md only"               false README.md
rust_case "unknown top-level file"       false unknown.txt
rust_case "Cargo.lock only"              true  Cargo.lock
rust_case "workspace Cargo.toml"         true  Cargo.toml
rust_case "crate source"                 true  crates/micold-core/src/a.rs
rust_case "crate test fixture"           true  crates/micold-core/tests/fixtures/a.json
rust_case "crate Cargo.toml"             true  crates/micold-e2e/Cargo.toml
rust_case "clippy.toml"                  true  clippy.toml
rust_case "rust-toolchain.toml"          true  rust-toolchain.toml
rust_case "mise.toml"                    true  mise.toml
rust_case ".cargo/config.toml"           true  .cargo/config.toml
rust_case "ci.yml (workflow file only)"  true  .github/workflows/ci.yml
rust_case "release.yml"                  true  .github/workflows/release.yml
rust_case "workflow-local action"        true  .github/actions/x/action.yml
rust_case "script"                       true  scripts/anything.sh
rust_case "ci/flakes.yaml (triage data, #2716)" true ci/flakes.yaml
rust_case "shell suite"                  true  scripts/tests/anything.test.sh
rust_case "chart"                        true  deploy/helm/micold/values.yaml
rust_case "Dockerfile"                   true  packaging/web/Dockerfile
rust_case "packaging image"              true  packaging/basic/Containerfile
rust_case "protocol package"             true  packages/protocol/src/index.ts
rust_case "CHANGELOG.md (nothing embeds it)" false CHANGELOG.md
rust_case "doc read by a test"           true  docs/user-guide/reviewing-changes.md
rust_case "user guide page a suite reads" true  docs/user-guide/web-client.md
rust_case "skill a suite reads"          true  .claude/skills/x/SKILL.md
rust_case "site stage"                   true  site/stage.sh
rust_case "autopilot eval"               true  evals/autopilot/x.json
rust_case "spec a quickstart test reads"  true  specs/027-sandboxed-daemon-runtime/quickstart.md
rust_case "spec contract a test reads"    true  specs/orchestrator/contracts/routed-envelope.md
rust_case "spec the 552 suite reads"      true  specs/014-hide-agent-worktrees/spec.md
rust_case "spec checker fixture (010)"    true  specs/010-daemon-session-persistence/spec.md
rust_case ".config/nextest.toml"          true  .config/nextest.toml
rust_case "rustfmt.toml"                  true  rustfmt.toml
rust_case "root package.json"             true  package.json
rust_case "release-please config"         true  release-please-config.json
rust_case "release-please manifest"       true  .release-please-manifest.json
rust_case ".dockerignore"                 true  .dockerignore
rust_case "assets"                        true  assets/icon.svg
rust_case ".claude/settings.json"         true  .claude/settings.json
rust_case ".claude/agents"                true  .claude/agents/x.md
rust_case "the attributes file itself"   true  .gitattributes
rust_case "generated client tokens"      true  apps/client/src/theme/tokens.generated.ts

d="$(new_repo)"
mkdir -p "$d/apps/client/src"
printf 'a\n' > "$d/apps/client/src/a.ts"; printf 'fn a() {}\n' > "$d/crates/micold-core/src/a.rs"
commit_in "$d" mixed
run_rust "Rust among client" true "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
mkdir -p "$d/apps/client/src"; printf 'a\n' > "$d/apps/client/src/a.ts"; commit_in "$d" client
run_rust "unresolvable base ref" true "$d" origin/nope HEAD
run_rust "all-zero base" true "$d" 0000000000000000000000000000000000000000 HEAD
run_rust "FORCE_FULL_CI over client-only" true "$d" HEAD~1 HEAD FORCE_FULL_CI=1
run_rust "FORCE_FULL_CI=false over client-only" false "$d" HEAD~1 HEAD FORCE_FULL_CI=false
rm -rf "$d"

# An unreadable diff: a corrupt object makes `git diff` fail after the refs resolve.
d="$(new_repo)"
printf 'a\n' > "$d/docs/page.md"; commit_in "$d" docs
tree="$(git -C "$d" rev-parse HEAD^{tree})"
rm -f "$d/.git/objects/${tree:0:2}/${tree:2}"
run_rust "unreadable diff" true "$d" HEAD~1 HEAD
rm -rf "$d"

d="$(new_repo)"
run_rust "empty diff" false "$d" HEAD HEAD
rm -rf "$d"

echo
if [ "$failures" -ne 0 ]; then
  echo "classify-change: $failures of $cases case(s) failed"
  exit 1
fi
echo "classify-change: all $cases cases passed"
