---
feature: 2206-structured-auto-permission-mode
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md (not opened: quick audit, see "What was not audited")
verified_at: 4d1f224
mode: quick (no mutation), inline in the close unit, so not independent of the autopilot run that wrote the tests
verdict: PASS_WITH_GAPS
---

# TDD verification, #2206

**PASS_WITH_GAPS**: every acceptance criterion except SC-002 has a test through a real entry point and no existing test was weakened, but test-first order cannot be shown (no cycle log; M1 landed as one squashed commit) and test strength is unmeasured (no mutation run).

## Test-first evidence

The feature was not planned through the TDD extension: no `tdd/test-list.md`, no `tdd/cycle-log.md`. Tasks T001, T002, T006, T008, T010, T012, T014, T019, T023 are written "Test first" in `tasks.md`; the history cannot confirm it.

| Behaviour group | Class | Why |
|---|---|---|
| M1 (T001-T018) | LIKELY | `c236af6` carries tests and source together; #2214 is a squash |
| M2 (T019-T025) | LIKELY | `ed66438` carries tests and source together |
| Review fixes (`668271e`, `02f9646`) | LIKELY | each adds the test beside the fix (M2 B F1) |

Existing tests changed by the feature (range `9d4f8a3..ed2756b`, limited to the feature's files):

- `apps/client/tests/projects/promptPrefill.test.tsx`: four `created` expectations gain `structured: true, permissionMode: "auto"`. Stricter, not weaker: the default is now asserted.
- `crates/micold-daemon/tests/structured_permission_mode.rs`: `ALL[1..]` loop became `ALL.iter().filter(!is_default)`, so Auto joins the switch loop; stricter.
- `crates/micold-core/tests/schema_hash.rs`, `protocol_roundtrip.rs`, `version.rs` pins: protocol version 107 to 108 and the schema hash moved with the wire change; expected.
- `crates/micold-daemon/tests/orchestrator/ws_structured.rs`: the M1 test that asserted an absent mode is Default now names `default` explicitly (drift-M2.md); the absent-mode behaviour moved to the new `default_mode` tests.
- No assertion removed, loosened, skipped, or filtered out; no threshold lowered. Other removals in the range belong to #2207/#2208 merged from main.
- `apps/client/e2e/stack/fake-cli/claude` (stack stand-in, `4d1f224`): now reports the launched `--permission-mode` in its `init` (a default launch still reports `default`; `set_permission_mode` updates it). Behaviour-preserving for the other stack specs; test support for the feature.
- `tasks.md`: T001-T025 ticked, none unticked; no test list to cross-check.

## Findings

- F1 [MEDIUM] No red-phase evidence for any behaviour. Remediation: none possible after the fact; recorded.
- F2 [MEDIUM] Test strength unmeasured: no `mise run mutants-diff` and no deliberate mutants in this unit (cloud, disk 9 GB free). SC-006 does name one manual mutant (remove the default, the probe must fail); its result is not recorded.
- F3 [LOW] Smell pass not done file by file; M1 and M2 review A and B (both CLEAN after fixes) covered test correctness per diff.

## Traceability (spec.md to tests)

| Criterion | Tests (entry point) |
|---|---|
| SC-001 default is Auto | `NewSessionDialog.test.tsx`, `promptPrefill.test.tsx` (web client, dialog); ws `default_mode` tests (orchestrator ws); kube probe create with no mode asserts `--permission-mode auto`; Playwright stack spec `apps/client/e2e/stack/structured.spec.ts` "#2206 US1" (chip "Mode: Auto", Auto kept after init with no `mode-auto-unavailable`) |
| SC-002 real classifier | NOT COVERED by an automated test: manual, real account; stand-in CLI covers the hand-over path (`structured_permission.rs`, mode-change fixture) |
| SC-003 stored modes kept | `session_store.rs` fixture of the four old modes plus a record without the flag |
| SC-004 switch takes effect | `structured_permission_mode.rs`, `structured_switch.rs`, `control.rs` (`set_mode_to_auto...`); `modeChip.test.tsx` for the client; Playwright stack spec `apps/client/e2e/stack/structured.spec.ts` "#2206 US1" (switch to Plan); the 2 s attach latency has no timing test |
| SC-005 en and pl strings | `apps/client/tests/i18n/*`, `permissionModes.test.ts` |
| SC-006 e2e fails without Auto | `scripts/local-stack-session-probe.sh` (kind), `scripts/tests/local-stack-session-probe.test.sh`; Playwright stack spec "#2206 US1" (`apps/client/e2e/stack/structured.spec.ts`, verified to fail with "Mode: Default" when the dialog default is Default); the one-off removal check is not recorded |
| FR-002/003/004/015 launch args and control line | `permission/mod.rs` unit tests, `control.rs` |
| FR-008/009 report mapping, `auto_unavailable` | `structured_permission_mode.rs`, `session.rs` unit tests |
| FR-011 capability and `daemon_needs_upgrade` | `orchestrator_link/mod.rs` (`permission_auto`), ws tests, `permissionMode.test.ts` |
| FR-012/013/014/017 web control, chip, Bypass confirm | `NewSessionDialog.test.tsx`, `modeChip.test.tsx`, `TranscriptView.test.tsx`, `refusal-reasons.test.ts` |
| FR-018 docs | `docs/user-guide/web-client.md`, `docs/daemon.md` (reviewed, not tested) |

No test traces to nothing that was found. Browser-level Playwright on the real stack is covered by `apps/client/e2e/stack/structured.spec.ts` "#2206 US1" (added in `4d1f224`; 6/6 chromium locally); the web UI details are covered by jest component tests, the daemon path by the kind probe.

## What was not audited

Suite run (milestone gates were green at M1 and M2; CI runs on #2217), mutation, coverage, the full smell catalogue, timing and flakiness, the rubric file itself.
