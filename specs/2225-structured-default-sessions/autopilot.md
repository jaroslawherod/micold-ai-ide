# Autopilot ledger — #2225 structured-default-sessions

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "every sessions should start in structured mode" / "also the one that are started by mcp"; labels: bug, enhancement, flow:feature, in-progress
- **Kind**: feature (switched from bugfix)
- **Effort**: default
- **Supervised**: no
- **Issue**: #2225
- **Worktree branch**: claude/project-thread-5od7mr
- **Started**: 2026-12-06
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2228 | design | merged | bacdd38 |
| #2229 | M1 | merged | bea1c25 |
| #2230 | M2 | merged | a226590 |
| (close) | close | open (draft) | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T013, T009a, T020 | full | web and client-API Claude sessions start structured (Auto); no dialog checkbox | #2229 | merged |
| M2 | T014–T019, T021 | full | MCP and work-order sessions start structured; restore keeps kind | #2230 | merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Non-Claude CLIs with no kind? | terminal; explicit structured refused | agent-resolved | specs/938-structured-session-mode FR-003 |
| D2 | spec | (dropped: desktop is gone) | — | orchestrator | round-1 finding 1 |
| D3 | spec | Web kinds? | plain-shell `terminal` stays; structured checkbox removed; terminal Claude only via API `structured:false` | orchestrator | round-1 finding 3 |
| D4 | spec | Wire shape? | `structured` optional: omitted => structured for Claude, false => terminal | orchestrator | round-1 finding 3 |
| D5 | spec | Where is the default? | core create paths (Catalog/State/ops); every caller listed | orchestrator | round-1 finding 2 |
| D6 | spec | MCP field? | optional `structured` on create_session/create_worktree, MUST | orchestrator | round-1 finding 4 |
| D7 | spec | Permission mode? | Auto, never Bypass | orchestrator | round-1 finding 5 |
| D8 | spec | Demo seed? | none found; removed, SC-001 = 9 | orchestrator | round-1 finding 2 |
| D10 | clarify | Clarify round 1 | no critical ambiguities; 2 agent-resolved | agent-resolved | spec.md#Clarifications |
| D11 | plan | Daemon wire for kind? | keep `kind: SessionKind`; orchestrator resolves; no `structured-default/1` | orchestrator | plan round-1 finding 1 |
| D12 | plan | Quickstart gate command? | `mise run gate` locally, `scripts/gate.sh` in cloud | orchestrator | plan round-1 finding 10 |
| D13 | plan | Plan round 2 (3 MED) | orchestrator worktrees send `session: None` (6b dropped; daemon work-order test kept); MCP e2e in `tokens` suite (only kind suite with a daemon); daemon-picked Auto supersedes #2206 FR-005, messages.rs doc updated | orchestrator | plan round-2 findings 1-3 |
| D14 | tasks | Milestones | US4 folded into M1 (same dialog change); US3 is one guard test, folded into M2; T021 (quickstart) left to close unit. speckit-analyze: C1 fixed by rewording spec FR-002(8)/US2 s6 to work-order session definitions; C2 T009a api-types; I1 plan file list; U1, C3, I3, A1, U2 applied. No fresh tasks reviewer: this unit has no Agent tool; orchestrator reviews before merge | unit | tasks.md |
| D15 | implement | M1 vs M2 split of the daemon-internal creates | ops::NewSession callers (MCP create_session, worktree/work-order session, run groups, review send) pass `Some(false)` in M1 so MCP/work-order behaviour is unchanged until M2 (T016/T017 wire the request flag); M2 must decide run groups and review send (not among FR-002's 8 entry points) | unit | full test run: 40+ MCP/review/run-group tests assume terminal |
| D16 | implement | Non-boolean `structured` on client API | refused as the API's `malformed` error (existing serde path), not `bad_request` | unit | ws_structured.rs |
| D17 | implement | Where T007 tests live | in tests/structured_default.rs beside T003 (same harness), not codex_opencode_start.rs | unit | crates/micold-daemon/tests/structured_default.rs |
| D18 | implement | Real-stack e2e | apps/client/e2e/stack/structured-default.spec.ts (stack, not mock): FAB, shortcut, pl; red on the pre-change daemon (3 failed, no transcript), green after; issue-worktree path covered by promptPrefill unit test | unit | Playwright chromium (system Chrome) |
| D19 | implement | Run groups and review send (D15 carry-over) | stay terminal (`Some(false)`): not among FR-002's 8 entry points; both type their prompt as one bracketed terminal paste (runs R4) | unit | runs.rs, state.rs review send |
| D20 | implement | Where the MCP structured tests live | `mcp_session_parameters.rs` (has the structured stand-in sandbox) and core `mcp_tools_catalog.rs::structured_flag`, not a new `mcp_create_session.rs` (that file exists, terminal stand-ins); work order asserted in `one_session_per_worktree.rs` (wired harness) instead of a new `work_order_session.rs` | unit | tests |
| D21 | implement | `structured` shape | field of `SessionParameters` (shared by CreateSession and StartSession); `structured:true` forces structured like a pick; `false` with model/effort/permission_mode refused invalid_input; audited as `structured=` | unit | core mcp/tools.rs |
| D22 | implement | M1 review MED: Auto with no availability fallback | the fallback is at launch (`follow_reported_mode`: init reporting default ⇒ Default + `auto_unavailable` notice); doc corrected and a test proves it for an MCP-created session | unit | mcp_session_parameters.rs an_mcp_session_whose_cli_lacks_auto_falls_back_with_the_notice |
| D9 | spec | Edge cases? | concurrency, browser, Out of Scope added; US3 s3 dropped | orchestrator | round-1 finding 6 |
| D23 | milestone (M2 escalated) | MCP `create_session`/`create_worktree` now start Claude Code structured by default, but `send_session_input`, `read_session_output` and `interrupt_session` work only on a terminal (`state.primary_pty`), so an agent can no longer drive a session it created without `structured: false`; how should M2 resolve this? | 1: structured paths in send_session_input, read_session_output, interrupt_session, in M2 (spec FR-007a, plan 6b, T019a) | user | answered 2026-12-07 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| spec | 1 | spec.md | e818c8d6 | e818c8d6:4b5a7ef8 | changes requested (3 HIGH, 2 MED, 2 LOW); all applied |
| spec | 2 | spec.md | (fix) | n/a | passed-with-fixes (0 HIGH, 2 MED, 4 LOW); all applied; orchestrator accepts, no round 3 |
| plan | 1 | plan.md, research.md, data-model.md, quickstart.md, contracts | (pre-fix) | n/a | changes requested (3 HIGH, 4 MED, 4 LOW); all applied (1 per D11, 10 per D12; 9: pseudo check dropped, none exists) |
| plan | 2 | plan fix diff | 8e758c18 | n/a | passed-with-fixes (3 MED); all applied per D13; orchestrator accepts, no round 3 |
| tasks | 1 | tasks.md | n/a | n/a | tasks review r1: CHANGES, fixes applied, no round 3 (orchestrator) |
| M2 diff A | 1 | origin/main...working tree | (pre-commit) | n/a | code-review high: 3 important + 3 nit. Fixed: fmt; e2e left 5 sessions running (now ends them); audit lacks `structured` (added); duplicated test helpers (core reuses `parameters`; e2e reuses relay's `binding_files`/`server_entry`). Open: finding 1 (session tools need a terminal) → escalation |
| M2 gate | — | M2 | — | — | scripts/gate.sh: fmt and clippy (core, workspace, -D warnings) green; stopped at tests (cargo-nextest missing). Targeted cargo test green: core mcp_tools_catalog, daemon mcp_session_parameters, one_session_per_worktree, mcp_create_session, mcp_cross_session, mcp_default_prompt; e2e tokens compiles (skips without kind). Full daemon run before the as_terminal fix: only root/env-only failures left besides the 3 MCP binaries since fixed |
| M2 red runs | — | M2 | — | — | on bea1c25 with only tests applied: core structured_flag did not compile (no `structured` field); mcp_session_parameters 4 FAILED (no_parameter…structured_in_auto: Terminal; structured_false…both_tools; a_bad_structured: not refused; an_mcp_session…fallback: never flagged, session terminal); one_session_per_worktree a_work_order_creates…: kind Terminal. Green after the change. tokens::mcp_structured: no kind binary here, red/green left to CI's kind job |
| M2 D23 red runs | — | M2 | — | — | on 5348f84 with only the tests: mcp_session_parameters send_and_read_drive_a_structured_session and interrupt_reaches_a_structured_session_in_a_turn FAILED (send_session_input: conflict "has no running process", no terminal). Green after the change; core plain.rs 2 unit tests green. tokens::mcp_structured compiles, skips without kind: red/green left to CI's kind job |
| M2 gate (D23) | — | M2 | — | — | scripts/gate.sh: fmt, clippy (core, workspace, -D warnings) green; stopped at tests (cargo-nextest missing). Targeted cargo test green: daemon mcp (275), mcp_cross_session, mcp_session_parameters, mcp_create_session, mcp_audit_log, structured_input, mcp_binding_spawn; core --all-targets green but 2 root-only settings tests (unreadable file as root) |
| M2 diff B | — | M2 D23 | — | — | not run: this unit has no Agent tool for a fresh-context reviewer; orchestrator reviews before merge |
| M1 diff | — | M1 | — | — | not run: unit has no Agent tool; gate (cloud): fmt, clippy -D warnings, cargo test --workspace (nextest missing) green except root/env-only tests (5 root_only list + session_extras signed commit) and shell suites container-runtime, local-stack-kind (no container runtime); stack Playwright structured*.spec.ts chromium green, red on pre-change daemon |
| M2 D23 diff | 1 | be3e305 | be3e305 | n/a | review found 4; all fixed: interrupt_session checks for an open turn (read-only) before asking and binds the asked process and turn; tests for stopped-session Conflicts, no-turn interrupt without asking, saved transcript read; interrupt test waits for the stand-in to see the user line; plain tail byte cap (2000 x 200) |
| close diff | — | specs-only | — | — | not run: close unit has no Agent tool; orchestrator reviews before merge |
| tdd-verify | 1 | a59c24a5d..a2265901 | 15f003c | n/a | FAIL (process only; 5/5 manual mutants caught, 19/19 AC tested) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Work-order sessions have no e2e (daemon test only, `one_session_per_worktree.rs`); no own test, and restarting a saved Terminal session is untested (tdd T023).
- `interrupt_session` e2e (`tokens::mcp_structured`) reaches only its confirmation, not a real interrupt.
- tdd-verify FAIL (process): no test-list/cycle-log, M1 reds unrecorded, squashed history (T022). Also T026 daemon-level restore test, T027 issue-worktree on real stack, T028 `KindRefusal::PlainShell` without caller. See tdd/verification.md.

M1 diff review (fresh, round 1): CLEAN. Its MED (catalog.rs `new_session_kind` fallback) handled in M2 per D22; its LOW (messages.rs doc describes M2 behaviour) is true now that M2 lands.

- CI red (PR #2230, kind tokens suite; main's last kind run green): `mcp_structured` and `relay` ran in parallel on one daemon and project, each finding its Claude session's MCP binding file by listing every running CLI's, so they read each other's (relay got 400 from the upstream instead of 403), and the MCP `tools/call` read timed out at 15s under that load (WouldBlock). Fix: a `claude_sessions_lock` both tests hold; `http_post_within` with 90s for tool calls. ops/restart failures in the log are the expected seeded-breakage ones (PR #2229 merged bea1c25).
- CI red on 8045abe (part 4 findings; part 3's interference theory was wrong): `mcp_structured` listed sessions on the one `ws` it had left unread through `interrupt_session`'s 60 s confirmation wait, and the orchestrator dropped that slow reader, so every later `list_sessions` on it failed until the 60 s timeout. Its panic skipped the end-session loop, leaving 5 Claude sessions running; `relay` then picked one of their binding files and got 400 (valid, live token) instead of 403. Fix: `listed` asks on a fresh connection each time; created sessions end in a `Drop` guard, so they end even after a panic. The lock stays (both tests scan every CLI's binding file). `sandbox_real_no_outbound_still_resolves_names`: M2 touches no sandbox code and main's sandbox job is green, so it is outside this flow (DNS in the runner); rerun.
