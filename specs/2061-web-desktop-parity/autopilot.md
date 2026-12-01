# Autopilot ledger — #2061 web-desktop-parity

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Web client (apps/client, packages/protocol) must become the full replacement for the removed iced desktop app (#2048 / #1959); today read-only; must create, send to and end sessions; i18n required; check latest npm/crates versions before adding deps. labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2061
- **Worktree branch**: claude/project-thread-gh4fr2
- **Started**: 2026-12-01
- **Phase**: milestones
- **Next step**: wait for CI on the M1c PR and merge it; then M2 in a fresh thread

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2060 | previous run on branch | merged | 2021582 |
| #2063 | M1a | merged | f22161c |
| #2064 | M1b | merged | 1e70bce |
| #2065 | M1c | open | — |
| #2062 | design (spec, plan, tasks) | merged | 7aa73ba89 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1a | T001–T011 | full | daemon byte log, protocol types, authz (tests only) | #2063 | merged f22161c |
| M1b | T012–T016 | full | orchestrator session control + terminal over WS (tests only) | #2064 | merged 1e70bce |
| M1c | T017–T030 | full | web client UI + e2e: start, type, resize, scrollback, end | #2065 | open |
| M2 | T031–T042 | full | rename, paste, switching, lost connection, resume proof | — | pending |
| M3 | T043 (provisional) | full | projects and worktrees | — | pending |
| M4 | T044 (provisional) | full | structured agent sessions | — | pending |
| M5 | T045 (provisional) | full | review, navigation, settings | — | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | May every signed-in user run sessions on a daemon they can see (spec Assumption)? | yes (jaro, 2026-12-01); isolated in orchestrator/authz.rs may_drive (research R8) | user | spec.md Assumptions |
| D2 | spec | SC-006 lets a desktop inventory item be dropped with jaro's sign-off | assumed allowed, needs jaro sign-off per item | — | spec.md SC-006 |
| D3 | M1c | 1735's bundle check refuses any terminal emulator (FR-017), but #2061 FR-012 ships xterm | bundle-check.mjs allows exactly @xterm/xterm, @xterm/addon-fit, @xterm/addon-unicode11 (T017 pins, npm view 2026-12-01: 6.0.0, 0.11.0, 0.9.0); node-pty, hterm, term.js, unscoped xterm and other @xterm/* still fail | agent | scripts/tests/bundle-check.test.sh |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| M1c conformance (B, sonnet) | 1 | M1c diff | 6f72af0 | - | CHANGES F1-F2 resolved by CI evidence; F3 ledger updated |
| M1b code (A, opus high) | 1 | M1b diff | 3ee44ac | 52349da:3ee44ac | CLEAN; minors F1-F3 logged as M2 follow-ups |
| M1b conformance (B, sonnet) | 1 | M1b diff | 3ee44ac | 52349da:3ee44ac | CHANGES: F1 drift-M1b.md written; F2 tdd/cycle-log.md (red not run, stated); F3 noted in drift; F4 T042a/T042b added. Re-review pending |
| plan+tasks | 1 | plan.md, tasks.md | 4a67aa2 | — | findings 1-5 applied (M1 split into M1a/M1b/M1c, plan table matched, TDD red/green split, i18n tasks T022-T023, authz regression + pinned versions), re-review pending |
| spec | 2 | spec.md | dce70d1 | — | passed (per orchestrator) |
| spec | 1 | spec.md | 32df015 | 32df015340b63b927182c5e6b6c8118165276db2:20215827172c4734346067d51c7686dbff5e4cc0 | findings F1-F6 applied, re-review pending |
| A | 1 | full | 3ee44aca48e19acc0df162801c545d87992475b9 | 52349dae8b95f5a56dd87beab43d65c0ebf0cf23:3ee44aca48e19acc0df162801c545d87992475b9 | CLEAN |
| B | 2 | scoped | d998d8f4d9af7e178a30558a556b8e47f7026f67 | - | CLEAN |
| M1c diff A | 1 | origin/main...HEAD (code-review high) | 6f3c65e1d | — | 8 findings: 5 important fixed (gap on clamped resume, provider reset per daemon, end-dialog cancel while busy, theme without reopen, replaced stream ends the first), 3 nits fixed (unknown_provider/unsupported keys, refusal cleared on open, onBinary) |

## Declined review findings

- M1a review A nit: `refuse_drive` answers a failed directory list with a typed `internal` error instead of closing the socket; a write keeps the socket open on purpose (declined).

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- M1b done: daemon-less kinds served only for the socket's `open_terminal`s (else `refused/terminal_not_open`).
- M1b done: the daemon sends no `SessionExited`; protocol 85 → 86 adds `DaemonMsg::TerminalLogEnded {exit_status}` at PTY EOF, relayed as `terminal_ended`. Still open (M2): reopen the log after a supervised restart of the primary (new epoch → `terminal_reset`).
- M1b: "Terminal" kind = `SessionCreate` (default provider) then `SessionKill` + `SessionOpenShell(1)` (R3); the stream and input address `Shell(1)` (first live shell, else Primary).
- M1b open: input serials are stamped per open terminal from the summary's `input_serial`; two sockets typing into one session may go stale (M2 switching).
- M1b open: create/end/open await on the socket loop (create up to 30 s); `rename_session` still `unsupported` (M2).
- M1b local gate: fmt, clippy -D warnings clean; core tests and daemon lib/orchestrator/terminal_log green except root-only permission tests.
- M2 (review A F1): terminal.rs:205 daemon conversation Err sets no `ended` and queues no `terminal_ended`.
- M2 (review A F2): ws.rs:497 `Terminals.open` keyed by the raw session string, not daemon + canonical SessionId.
- M2 (review A F3): terminal.rs:207 unbounded control channel, no backpressure.

- US1 split into M1a, M1b, M1c and M2 (milestones.md rule 3: each about 800 lines or fewer); epic milestones stay M3-M5.
- Plan and tasks written by one unit without reviews (no Agent tool): plan review and tasks review still owed, then speckit-analyze and checklist closing.
- Plan decision: daemon raw output log (4 MiB ring, byte offsets) instead of grid frames, research R1; rename reuses WorktreeRename (R7); T001 (M1a) confirms shell-primary create (R3).
- M1c review B ran (orchestrator, sonnet): F1/F2 resolved by evidence: CI job `client-e2e-stack` (ci.yml:315, required by `ci complete`) runs e2e/stack in Chromium, Firefox and WebKit, so T028/T029 are proven by CI on PR #2065; the stack spec's red step was not recorded (gap noted).
- M1c e2e/stack/terminal.spec.ts not run locally (no Playwright browsers downloadable, no daemon build in the sandbox); the mock e2e ran in Chromium (local Chrome), 18/18 pass. The stack suite runs in CI (`client-e2e-stack` job) in all three browsers.
- M1c CI red (run 46627157389, job `web client e2e on the real stack`): all three terminal.spec.ts tests timed out waiting for `terminal-view` in every browser. Cause: the orchestrator's `create_session` sent `SessionCreate` with `allow_additional_session: false`; the seeded stack has a session at both locations, so the daemon refused `occupied` and the dialog never opened a session. Fix: the web "New session" is an explicit request (FR-015), so it now sends `true` (directory.rs). Other non-success jobs in that run were skipped or still running.
- M1c CI red (run 46629156159, head f077b833): job `build + test (ubuntu-latest)` failed on `ws_session_control::providers_are_listed_and_sessions_created_and_ended`, which pinned the old refusal of a second create at an occupied location. The previous fix (web create sends `allow_additional_session: true`, FR-015) made that create succeed. Test updated to pin the new behaviour (a second, distinct session is created beside the first; both are ended); passes locally. `mutants on the diff` failed its baseline on the same test (exit 4), and it is advisory (`GUARDRAIL_MUTANTS_BLOCK: "false"`). `web client e2e on the real stack` passed on that run.
