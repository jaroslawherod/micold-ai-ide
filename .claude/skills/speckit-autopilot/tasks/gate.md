# Task: run the local checks

When: a task file sends you here. **GitHub Actions on the PR is the gate**: `ci complete` green,
checked by `wait-merge.sh` before it merges. Locally a unit runs only cheap checks, picked by what
the diff touches, so a failure it can find in a minute does not cost a CI round trip.

**Gate list, before a task starts.** Write into the task's ledger row ([../rules/phases.md](../rules/phases.md)) the
gates that apply (*Gates run*) and those left out with the reason (*Gates excluded*), from this
file and CI's plan (#2463). Examples: a docs task has no Rust build; the real-runtime sandbox job
and e2e run on demand only (#2475); mutants run for changed crates only. Fill each result when the
gate finishes. A gate list is the `gates` template (`gate`, `status` `run` or `excluded`, `result` or
`reason`; [formats](../schemas/formats.md)); `handoff-check.sh` reads it in a YAML ledger.

| Diff touches | Command |
|---|---|
| Rust code or tests | `scripts/autopilot/scoped-gate.sh`: fmt, then clippy and tests of the changed crates |
| Scripts | `bash scripts/tests/<the suite of the changed script>.test.sh` |
| Docs-only (`docs/`, `*.md`, `specs/`, `.claude/skills/`, `.claude/agents/`, ledgers) | `scripts/checks/check-doc-set-complete.sh origin/main HEAD`; no test, no wording review. A touched `spec.md` also `scripts/checks/check-criteria-observables.sh specs/<dir>/spec.md` |

- **Never run the full gate or a workspace-wide test run** in a unit: no `mise run gate`, no
  `mise run test`, no `cargo test --workspace`. Each links one executable per top-level `tests/*.rs`
  file across the workspace (hundreds), the IO-bound cost that left units waiting on the build lock
  for tens of minutes. CI runs all of it. `mise run gate` stays an optional pre-check for a human.
- **While writing code or a test**: `mise run check` (no linking) or one targeted test,
  `scripts/dev/build-lock.sh cargo test -p <crate> <test_name>`; `mise run test-core` for core-only
  changes. See `docs/development/shared-build.md`.
- **A push needs no local record.** Nothing blocks `git push` on a local gate; a red CI is the gate
  failing: [red-ci.md](red-ci.md).
- **Detach anything slow** (the scoped gate on a large crate) and wait with `hold.sh`
  ([../rules/waiting.md](../rules/waiting.md)); its `DONE` line carries the exit code:

  ```bash
  log="$SCRATCHPAD/check-$(date +%s).log"
  setsid nohup bash -c 'scripts/autopilot/scoped-gate.sh; echo "GATE_EXIT=$?"' >"$log" 2>&1 &
  ```

  A plain background task can be killed while it waits on the build lock.
- **Free disk first.** If `df` shows under 20 GB free on the target's filesystem, run
  `mise run sweep` (the `reclaim-disk` skill) before a build.
- **Changed a `cfg(target_os = …)` arm?** Also run
  `scripts/dev/build-lock.sh cargo check --workspace --target aarch64-apple-darwin` (no linking).
- **Changed how sessions run in a container** (the sandbox code or the image's build files)? CI's
  sandbox job runs the real-runtime suite; say in the PR body that it is left to CI.
- **Changed how something looks?** (In the chore flow that is not a chore: return `NEXT:`.) Check
  it in the web client's Playwright screenshots (`mise run client-e2e`).

Next: the task that sent you here.
