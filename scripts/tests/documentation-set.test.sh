#!/usr/bin/env bash
# Asserts the documentation-set declaration in `.gitattributes` classifies paths as intended.
#
# The declaration is the single source of truth for "which paths cannot affect what is built"
# (feature 023, FR-003). Two consumers read it through the same matcher, `git check-attr`:
# `scripts/ci/classify-change.sh` (which paths did this change touch) and
# `crates/micold-core/tests/documentation_is_not_read.rs` (which paths may no test read). This
# test pins the verdicts so neither consumer has to guess, and so a careless pattern edit fails
# here rather than by silently skipping a build.
#
# `set` means documentation. Both `unset` and `unspecified` mean code -- the default is code, so a
# path stays code until someone declares otherwise.

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

failures=0

expect() {
  local path="$1" want="$2" got
  # `--` guards paths that could look like options; check-attr is pure pattern matching, so a path
  # that no longer exists (a deleted file) still answers correctly.
  got="$(git check-attr micold-docs -- "$path" | sed 's/.*: micold-docs: //')"
  if [ "$got" != "$want" ]; then
    printf 'FAIL  %-46s want=%-12s got=%s\n' "$path" "$want" "$got"
    failures=$((failures + 1))
  else
    printf 'ok    %-46s %s\n' "$path" "$got"
  fi
}

echo "== documentation (skippable) =="
expect docs/user-guide/settings.md                set
expect docs/development/component-library.md      set
expect specs/023-docs-only-ci-skip/spec.md        set
expect specs/001-app-shell-about/spec.md          set
expect README.md                                  set
expect CLAUDE.md                                  set
expect LICENSE                                    set
expect .claude/skills/reclaim-disk/SKILL.md       set
expect .claude/agents/autopilot-unit.md           set
expect .orchestrator/ledger.md                    set
expect .specify/memory/constitution.md            set
expect .specify/templates/plan-template.md        set
expect .specify/extensions/tdd/commands/speckit.tdd.run.md set
expect .specify/extensions/tdd/templates/tdd-loop-playbook.md set

echo
echo "== deleted paths still classify (check-attr never touches the worktree) =="
expect docs/gone/removed-page.md                  set
expect specs/999-removed/spec.md                  set
# Covers `/*.png`. It was a real root-level screenshot until it was deleted as orphaned; the
# verdict is unchanged, which is the property this section exists to pin.
expect dialog-list.png                            set

echo
echo "== the changelog is documentation =="
# It was compiled into the desktop app's "what's new" view (`metadata.rs`, retired with the app in
# #1959 and #2491); nothing embeds it now, so `/*.md` covers it.
expect CHANGELOG.md                               set

echo
echo "== read by a test, so NOT documentation =="
# `crates/micold-core/tests/quickstart_a_runs_everywhere.rs` reads feature 027's quickstart: its §A
# table names the gates the three-platform matrix must run, and the test holds `ci.yml` to it. A
# change to that table has to run the suite, or the gate never sees the edit it is there for. The
# `-micold-docs` line must come after `specs/**`.
expect specs/027-sandboxed-daemon-runtime/quickstart.md unset
# Its neighbours are unaffected -- the exception is one file, not the feature's directory.
expect specs/027-sandboxed-daemon-runtime/spec.md  set
expect specs/027-sandboxed-daemon-runtime/tasks.md set
# The same exception, for the same reason: feature 028's Part A is a list of commands, and the same
# test holds each one to a task that exists and a filter that selects something.
expect specs/028-client-managed-daemon/quickstart.md unset
expect specs/028-client-managed-daemon/spec.md     set
expect specs/028-client-managed-daemon/tasks.md    set

# The same shape, 006 BUG-009: `crates/micold-core/tests/settings_contract_examples.rs` loads the
# `settings.json` example in each settings contract through the real store. Only the contracts that
# show one; a sibling contract stays documentation.
expect specs/003-material-design-layout/contracts/settings-schema.md         unset
expect specs/006-real-terminal-emulator/contracts/settings-schema.md         unset
expect specs/027-sandboxed-daemon-runtime/contracts/sandbox-settings-schema.md   set
expect specs/027-sandboxed-daemon-runtime/contracts/container-runtime.md       set

echo
echo "== code (everything not declared) =="
expect crates/micold-core/src/lib.rs              unspecified
expect crates/micold-daemon/src/lib.rs           unspecified
expect .github/workflows/ci.yml                   unspecified
expect Cargo.toml                                 unspecified
expect Cargo.lock                                 unspecified
expect rust-toolchain.toml                        unspecified
expect scripts/dev/build-lock.sh                      unspecified
expect scripts/ci/classify-change.sh                 unspecified
expect assets/fonts/Roboto-Regular.ttf            unspecified
expect .gitattributes                             unspecified
# Markdown is documentation only at the repository root; a .md that is part of a crate is not.
expect crates/micold-core/README.md               unspecified
# Only `skills/` under `.claude`; the rest of that directory is the app's runtime state.
expect .claude/worktrees/feat-x/src/lib.rs        unspecified
expect .claude/settings.local.json                unspecified
# #3060: the flow framework is code, its Markdown too.
expect flow/skills/run-flow/SKILL.md              unspecified
# Only the `.specify` prose; scripts and config there are read by tooling.
expect .specify/scripts/bash/common.sh            unspecified
expect .specify/extensions.yml                    unspecified
expect .specify/feature.json                      unspecified
expect .specify/workflows/speckit/workflow.yml    unspecified
expect .specify/extensions/tdd/extension.yml      unspecified

# #3060: other projects load this repository as an action; its archive leaves the screenshots out, and nothing else.
for want in specs/x/img/a.png:set specs/x/spec.md:unspecified flow/action.yml:unspecified docs/a.png:unspecified; do
  got="$(git check-attr export-ignore -- "${want%:*}")"
  if [ "${got##*: }" = "${want##*:}" ]; then echo "ok    export-ignore of ${want%:*} is ${want##*:}"
  else echo "FAIL  export-ignore: $got, want ${want##*:}"; failures=$((failures + 1)); fi
done

echo
if [ "$failures" -ne 0 ]; then
  echo "documentation-set: $failures failure(s)"
  exit 1
fi
echo "documentation-set: all assertions passed"
