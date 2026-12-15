# Autopilot ledger — #1736 web-viewer-read-only

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1736 "feat: web client — transcript read-only for viewers (hide composer and actions)" (triaged 2026-12-07; remaining scope: viewer sees no composer or changing action). labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #1736
- **Worktree branch**: feat/1736_triage-web-live-transcript
- **Started**: 2026-12-08
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2313 | Design | merged | 8ef57b124df15520b94a7ff65c1afe050094e6ce |
| #2331 | M1 | merged | be316f946ea3073a03b00903cdbd3659e83a2d29 |
| #2586 | M2 | merged | bb50a566cde98c3ddbe0677b0f4c0ba5ec72aa78 |
| #2589 | M3 | merged | 612d99a28d0bf690d90f95f1b6d1728ca7060ad9 |
| #2593 | Close | open | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | Server refuses viewer writes, pushes auth_ok/role_changed; first viewer.spec.ts | #2331 | merged |
| M2 | T016–T024 | full | Viewer's session view read only, role change live | #2586 | merged |
| M3 | T025–T031 | full | No app-wide changing entry point for a viewer | #2589 | merged |

US1 (16 tasks) split along its scenarios: M2 session view (scenarios 1-5), M3 remaining FR-004 entry points. US3 (browser test) has no milestone of its own: per Constitution I each milestone carries its part of `viewer.spec.ts` (analyze C1); plan *Suggested milestones*, *Constitution Check* and research R6 updated to match. T032 (quickstart results, no code) left to the close unit.

## Tasks

| Task | Assignee | Model, effort | Executes | State | PR | Gates run | Gates excluded |
|---|---|---|---|---|---|---|---|
| T016 | M2 unit | opus, high | unit | done | #2586 | jest client transcript/readOnly 18/18 + protocol caller mock 85/85: green; tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T017 | M2 unit | opus, high | unit | done | #2586 | jest client transcript/readOnly 18/18 + protocol caller mock 85/85: green; tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T018 | M2 unit | opus, high | unit | done | #2586 | jest client transcript/readOnly 18/18 + protocol caller mock 85/85: green; tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T019 | M2 unit | opus, high | unit | done (written; red/green only in CI) | #2586 | tsc typecheck + eslint: green; CI client-e2e-stack: pending | local stack e2e: needs the daemon stack, run in CI; scoped-gate.sh: no Rust change |
| T020 | M2 unit | opus, high | unit | done | #2586 | jest client transcript/readOnly 18/18 + protocol caller mock 85/85: green; tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T021 | M2 unit | opus, high | unit | done | #2586 | jest client transcript/readOnly 18/18 + protocol caller mock 85/85: green; tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T022 | M2 unit | opus, high | unit | done | #2586 | jest client transcript/readOnly 18/18 + protocol caller mock 85/85: green; tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T023 | M2 unit | opus, high | unit | done | #2586 | jest client transcript/readOnly 18/18 + protocol caller mock 85/85: green; tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T024 | M2 unit | opus, high | unit | done | #2586 | check-doc-set-complete.sh: complete | Rust/vitest: docs only |
| T025 | M3 unit | sonnet, high | unit | done | - | jest client full suite 225 suites / 2089 tests: green (readOnly 19/19, red 11 failed on the base src); tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T026 | M3 unit | sonnet, high | unit | done (written; red/green only in CI) | - | tsc typecheck + eslint: green; CI client-e2e-stack: pending | local stack e2e: needs the daemon stack and browsers (libglib missing), run in CI; scoped-gate.sh: no Rust change |
| T027 | M3 unit | sonnet, high | unit | done | - | jest client full suite 225 suites / 2089 tests: green (readOnly 19/19, red 11 failed on the base src); tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T028 | M3 unit | sonnet, high | unit | done | - | jest client full suite 225 suites / 2089 tests: green (readOnly 19/19, red 11 failed on the base src); tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T029 | M3 unit | sonnet, high | unit | done | - | jest client full suite 225 suites / 2089 tests: green (readOnly 19/19, red 11 failed on the base src); tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T030 | M3 unit | sonnet, high | unit | done | - | jest client full suite 225 suites / 2089 tests: green (readOnly 19/19, red 11 failed on the base src); tsc typecheck + eslint: green | scoped-gate.sh: no Rust change; viewer.spec.ts e2e: CI client-e2e-stack (needs the stack) |
| T031 | M3 unit | sonnet, high | unit | done | - | check-doc-set-complete.sh: complete | Rust/vitest: docs only |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Viewer may watch terminal/setup? | No, refused; follow-up | agent-resolved | spec.md Assumptions |
| D2 | plan | How does a role change reach the client (SC-004)? | Typed `auth_ok` + new unsolicited `role_changed`, sent from `revalidate` (1 s tick, AuthEvent, per request) | agent-resolved | research.md R2 |
| D3 | plan | Viewer settings page | Whole Settings page replaced by read-only notice for viewers | agent-resolved | research.md R5 |
| D4 | tasks | Milestone without an e2e test (US3 last)? | No: viewer.spec.ts grows in each of M1-M3 (Constitution I); 3 milestones | agent-resolved | constitution I, speckit-analyze C1 |
| D5 | verify | Red e2e job on PR #2331? | re-run the failed e2e job (structured-default.spec.ts:71 is another feature's flaky spec) | orchestrator | run 48753614534: only that job failed |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | - | de564ce4:b7a7f81b | CHANGES: 1 BLOCKER 2 MAJOR, fixed |
| Spec | 2 | fix diff | - | a9f9f1e9:b7a7f81b | CHANGES: 1 MAJOR (dismiss_env_notice), fixed; 2 MINOR wording, fixed prose only |
| Spec | 2 | spec | ed2889cebabaa716b639e25bb5b24971320c3b43 | cdaaa1c2f24ea03c738593d0555da8ab69718f39:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN |
| Plan | 1 | plan | - | 0086500f2a3ccddab459af5656dcf2b15b6f58e0:c6ce040d632095ae4e97970997c94a3dff416c76 | CHANGES: 1 MAJOR (SetupTag sends open_setup), fixed; 1 MINOR (R7 role mechanism), fixed |
| Plan | 2 | fix diff | - | 90c6e4c62b3ac1f5a966cd9ec8c82ad8336cb858:c6ce040d632095ae4e97970997c94a3dff416c76 | CHANGES: 1 MAJOR (control hook does publish AuthEvent; tick path untested), fixed |
| Plan | 3 | fix diff | - | df02c84b9e559a0569b60a278361159bc66647c9:7162579a0d1ef352ee82a5901b24b23c7811b37e | CLEAN; 1 MINOR (SNAPSHOT_TTL latency note), fixed prose only |
| Plan | 3 | design | d1caa743b4b798fdf9657bc48e843ea4d181466a | df02c84b9e559a0569b60a278361159bc66647c9:7162579a0d1ef352ee82a5901b24b23c7811b37e | CLEAN |
| Tasks | 1 | design | b0c1f0b81962b054e412386624074430e57dd735 | 0657dbb44f88ecf1505759a19785117e32514ae9:81712b0a572ae905a3a73162204d67297cff54ce | MINOR-ONLY 3 MINOR (T028 handler file, M3 tier to full, T029 review components), fixed prose only |
| Plan | 4 | design | 2e757681a7bcc01219953150b414632c17767848 | af504127b2f127937ac981900bed08850c8dc7ba:2e757681a7bcc01219953150b414632c17767848 | MINOR-ONLY 1 MINOR (plan M1 omits user guide), declined; fix diff since d1caa743 |
| Review A M1 (code-review high) | 1 | origin/main...HEAD | 2263e3f5a | - (WIP head, no snapshot taken) | CHANGES: 3 important (api types not generated: fixed by T006; report_view Follow: declined; demoted terminal streams: declined), 3 nits (fmt fixed, refuse_drive doc fixed, forbidden text declined) |
| Review A M1 (code-review high) | 2 | origin/main...HEAD | 1305cd1bc | b42ab46871e5a3df0cebe6b64a2124e5ea397097:1305cd1bc3c14a723af2ca10f44ca948207312da | CHANGES only by the declined report_view finding (spec FR-006); its misleading comment and guide wording fixed prose only; 4 nits: guide operator/projects fixed prose only, terminal streams and forbidden text declined (round 1), setRole unused declined (T010 adds it for M2) |
| Review B M1 (conformance, sonnet) | 1 | origin/main...HEAD | 126d51f71 | 3acc31e44b86b44b6cbae6d8fabb3897dd0e154c:126d51f71aad1fcd54483afeb50c8717594d3447 | CHANGES: F1 MAJOR plan drift unrecorded (fixed: drift-M1.md); F2 MINOR T008/T011 red not observed (noted, CI e2e); F3 MINOR setRole unused (declined, M2) |
| Review B M1 | 2 | fix diff | efc535d17871e408cf280ce6f28a769bfab71006 | 3acc31e44b86b44b6cbae6d8fabb3897dd0e154c:126d51f71aad1fcd54483afeb50c8717594d3447 | CLEAN |
| CI fix (client-e2e-stack) | 1 | PR 2331 fix diff | 3ebfc2b29d92381b79060d110fca425353be2e3f | 3ebfc2b29^:3ebfc2b29 | CLEAN |
| CI fix (client-e2e-stack) | 2 | PR 2331 fix diff (rebased head; Next click) | 8e2edc4f7e4d65e9a3559656f241a60deac6de85 | HEAD^:8e2edc4f7e4d65e9a3559656f241a60deac6de85 | CLEAN |
| Review A M1 (rebase onto main) | 3 | origin/main...HEAD | 9562ff7d1c0679d691f247a9bde6ee1c6378d22c | a5eadf2bccf076c5578f7aa4dddd43811a27fa06:9562ff7d1c0679d691f247a9bde6ee1c6378d22c | CLEAN |
| Review B M1 (rebase onto main) | 3 | origin/main...HEAD | 9562ff7d1c0679d691f247a9bde6ee1c6378d22c | a5eadf2bccf076c5578f7aa4dddd43811a27fa06:9562ff7d1c0679d691f247a9bde6ee1c6378d22c | CLEAN |
| A | 2 | 2331 | a674a9a442cce7f41e38fde6c5711f6787cba17f | ac4874fe47c23e0e2052f25c5fd1d67d0460a049:a674a9a442cce7f41e38fde6c5711f6787cba17f | CLEAN (merge of origin/main re-review) |
| B | 2 | 2331 | a674a9a442cce7f41e38fde6c5711f6787cba17f | ac4874fe47c23e0e2052f25c5fd1d67d0460a049:a674a9a442cce7f41e38fde6c5711f6787cba17f | CLEAN (merge of origin/main re-review; Verify ws_viewer 8, client_api 88, authz 6, ws_auth 14, api-types ok; e2e skipped) |
| A | 3 | 2331 | 4726b1795f27981cf1d4c21e7c54b0f5bf784edf | cacfb34f04bde1f8405208681c54887d54614a6b:4726b1795f27981cf1d4c21e7c54b0f5bf784edf | CLEAN (merge of origin/main conflict re-review, ws.rs send->self.send) |
| B | 3 | 2331 | 4726b1795f27981cf1d4c21e7c54b0f5bf784edf | cacfb34f04bde1f8405208681c54887d54614a6b:4726b1795f27981cf1d4c21e7c54b0f5bf784edf | CLEAN (merge of origin/main conflict re-review, ws.rs) |
| A | 4 | 2331 | 86d56160854055ba9eacda8d85f10bceca0e7300 | ce5ead305dced08c90f167adc8d5390c4997e807:86d56160854055ba9eacda8d85f10bceca0e7300 | CLEAN (merge of main a9a074307; static, no file overlap with PR) |
| B | 4 | 2331 | 86d56160854055ba9eacda8d85f10bceca0e7300 | ce5ead305dced08c90f167adc8d5390c4997e807:86d56160854055ba9eacda8d85f10bceca0e7300 | CLEAN (merge of main a9a074307; static, no file overlap with PR) |
| A | 5 | 2331 | 46a9a9fcd7e06f0637c0a7eea9ccc2f50741080b | 8ba28268582061171e033b889a28ee78d92e22b5:46a9a9fcd7e06f0637c0a7eea9ccc2f50741080b | CLEAN (merge of main 46a9a9fcd; only ws.rs jira field, no new request kinds) |
| B | 5 | 2331 | 46a9a9fcd7e06f0637c0a7eea9ccc2f50741080b | 8ba28268582061171e033b889a28ee78d92e22b5:46a9a9fcd7e06f0637c0a7eea9ccc2f50741080b | CLEAN (merge of main 46a9a9fcd; only ws.rs jira field, no new request kinds) |
| Review A M2 (code-review high) | 1 | origin/main...HEAD | 0ae9c6e8cc821ca5d7a7a2c2b95ac20130d65ee4 | 87e487b4101a8efa3cb1e7ae96202791b3cc6d3f:5c93f2d730b53d03b12c765470fffe960cc5eda9 | CHANGES: F1 MAJOR role kept after sign-out (fixed); F2 MAJOR ConfirmationHost Allow/Deny for viewer (fixed, gated); F3 MINOR asking kept on demotion (fixed); F4 MINOR menu-item ids never render (fixed); F5 MINOR attention label for viewer (declined) |
| Review B M2 (conformance, sonnet) | 1 | origin/main...HEAD | 0ae9c6e8cc821ca5d7a7a2c2b95ac20130d65ee4 | 87e487b4101a8efa3cb1e7ae96202791b3cc6d3f:5c93f2d730b53d03b12c765470fffe960cc5eda9 | CHANGES: F1 MAJOR no M2 cycle log (fixed, red not observed recorded); F2 MAJOR drift-M2.md missing (fixed); F3 MINOR role step checks only composer (fixed) |
| Review A M2 | 2 | fix diff | 0ae9c6e8cc821ca5d7a7a2c2b95ac20130d65ee4 | c87376da5d13efb194badc4e73ee676e18feeaa2:0ae9c6e8cc821ca5d7a7a2c2b95ac20130d65ee4 | CLEAN (confirmations replay to a new subscriber, real and mock) |
| Review B M2 | 2 | fix diff | 0ae9c6e8cc821ca5d7a7a2c2b95ac20130d65ee4 | c87376da5d13efb194badc4e73ee676e18feeaa2:0ae9c6e8cc821ca5d7a7a2c2b95ac20130d65ee4 | MINOR-ONLY: Verify protocol 86/86, client readOnly 18/18; F1 red not observed (recorded in cycle log) |
| Review A M2 (diff-review, sonnet) | 3 | 2586 | fccb0fd5723522824fbfe847a0ef472737b82c3a | f537ff9fd968f073bbe1bc8835ea0274c71d8d66:fccb0fd5723522824fbfe847a0ef472737b82c3a | MINOR-ONLY F1 ConfirmationHost unmounts dialog while gate closed (viewer cannot answer; accepted) |
| Review B M2 (conformance, sonnet) | 3 | 2586 | fccb0fd5723522824fbfe847a0ef472737b82c3a | f537ff9fd968f073bbe1bc8835ea0274c71d8d66:fccb0fd5723522824fbfe847a0ef472737b82c3a | MINOR-ONLY red not observed (disclosed in cycle log), e2e only in CI, drift recorded; Verify protocol 86/86, client 26/26, tsc 0 |
| Review A M2 (diff-review, sonnet) | 4 | 2586 | de3810ed24bb708f7d5e2382de159f8311e01ec1 | a29b0c16f0750df7679b352c76173b71456f0481:de3810ed24bb708f7d5e2382de159f8311e01ec1 | CLEAN merge of origin/main: no semantic conflict, PR files unchanged |
| Review B M2 (conformance, sonnet) | 4 | 2586 | de3810ed24bb708f7d5e2382de159f8311e01ec1 | a29b0c16f0750df7679b352c76173b71456f0481:de3810ed24bb708f7d5e2382de159f8311e01ec1 | CLEAN merge of origin/main: no semantic conflict, PR files unchanged |
| Review A M3 (code-review high) | 1 | origin/main...HEAD | 931853c6c303d9b44b8535515e360b2ba175b883 | 18eaec4a0ddae53ae22f56e04ab444d75cdda8c6:931853c6c303d9b44b8535515e360b2ba175b883 | CHANGES: F1 MAJOR settings.tsx Alt+N; F2 MAJOR Overview/Runs dialogs not gated; F3 MINOR Sidebar dialog state kept on demotion; F4 MINOR Settings notice shown for unknown role; F5 MINOR viewer loses existing review comments. Fixed F1-F4 (round 2 follows), F5 declined |
| Review B M3 (conformance, sonnet) | 1 | origin/main...HEAD | 931853c6c303d9b44b8535515e360b2ba175b883 | 18eaec4a0ddae53ae22f56e04ab444d75cdda8c6:931853c6c303d9b44b8535515e360b2ba175b883 | CHANGES: F1 MAJOR settings.tsx Alt+N (same as A F1); F2 MINOR no tests for Overview/Runs/narrow FAB gates. Verify readOnly 19/19, drift ok, TDD ok. Fixed F1, F2 (tests added; round 2 follows) |
| Review A M3 (code-review high) | 2 | 2589 | 616eabc61fd44c2f6ce535385d80a100c92a38dc | 2b078a20d0f2f1afc86aedfade623380a378b252:616eabc61fd44c2f6ce535385d80a100c92a38dc | CLEAN 1 MINOR (useChangingState setter not gated while read-only; no ungated caller, follow-up) |
| Review B M3 (conformance, sonnet) | 2 | 2589 | 616eabc61fd44c2f6ce535385d80a100c92a38dc | 2b078a20d0f2f1afc86aedfade623380a378b252:616eabc61fd44c2f6ce535385d80a100c92a38dc | CLEAN 2 MINOR (Settings shows nothing while role unknown, by design; cycle-log red not re-run). Verify readOnly 33/33, drift recorded |
| Review diff close | 1 | 2593 | 72dedd1341bad7e0a22c70dbdc4de55ab92cd9ac | 02f8ee6721cad31eccea0d9f7e78e5358d99c61d:8f67f8d9c75a1987fe232cda8f48ff3201a693cb | CLEAN 2 MINOR fixed prose only |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| tasks | analyze | I4 contract mislabels settings writes | `update_settings`, `set_jira_token`, `set_github_token(s)`, `set_label_mapping` are `Write` in classify.rs:167-171; owner-only kinds are `SettingsWrite` and the contract says they are unchanged |
| tasks | analyze | A1 interrupt/model in FR-004 vacuous | R5 records the client has no such control; SC-001 asserts their absence, which still holds if one is added later |
| tasks | analyze | U2 whole Settings page replaced loses preferences | Decision D3 (plan review): nearly every section writes; per-form gating is a follow-up |
| tasks | analyze | U5/U6 old client spurious writes, stale-UI error surface | M1 e2e (T011) covers the stale UI's refusal on the existing error surface |
| design | Plan r4 | F1 MINOR plan *Suggested milestones* M1 omits the user guide | Suggestions for the tasks unit only; tasks.md M1 (the binding list) carries the user guide. Editing plan.md now would stale the Tasks verdict for a MINOR |
| M1 | A r1 | report_view as Follow lets a viewer clear shared unread/attention | Contradicts spec FR-006 and its Clarification (report_view is viewer-allowed); recorded as a follow-up |
| M1 | A r1 | a demoted operator's open terminal/setup streams keep sending output | FR-008 scopes a demotion to the next request; input stays refused (Write). Follow-up recorded |
| M1 | A r1 | viewer refusal shows the owner-only `error.forbidden` text | Spec edge case: the existing error surface shows the refusal; M2 hides the composer. Follow-up recorded |
| M2 | A r1 | F5 MINOR: a viewer sees "Needs your answer" on an open permission card | MINOR wording; no requirement names it. Follow-up recorded |
| M3 | A r1 | F5 MINOR: a viewer loses existing review comments | The task hides the review drawer and line-comment tools (FR-004); read-only comment display is a follow-up |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

Manual quickstart §B pass in Chromium, Firefox and Safari (T032): not run, no browsers on the host (close unit).
T036: replace the fixed 2500 ms sleep in `ws_viewer.rs::a_role_change_is_pushed_once_not_on_every_tick`; needs a production hook to trigger the revalidation tick (tdd verification finding 4).
T037: split `viewer.spec.ts` into independent tests and widen the owner contrast (tdd verification findings 5, 6; needs CI e2e).
Tdd verification finding 7-8 (no test-list.md, magic literals) accepted.
Read-only terminal/setup view for viewers (refused for now).
`report_view` from a viewer marks a session read for everyone (unread/attention are not per user): scope it per user or ignore a viewer's report (review A M1).
Close a demoted user's open terminal/setup streams at the role change, not only refuse its next request (review A M1).
A viewer-specific refusal text instead of `error.forbidden` ("Only the orchestrator's owner may change this.") (review A M1).
Neutral wording, not "Needs your answer", on a permission card a viewer cannot answer (review A M2 F5).
`useChangingState` (apps/client/src/api/useMayChange.ts) gates only its read: a set made while read-only is kept until the next role change; make the setter a no-op while read-only (review A M3 r2 F1).
A viewer sees existing review comments read-only (review A M3 F5, declined).
Visual pass (`mise run client-e2e`) could not run locally: the host lacks the browsers' shared libraries (`libglib-2.0.so.0`); CI's client-e2e runs it.

## Tokens

Append-only, written at each phase end and at the handoff by `scripts/autopilot-tokens.py --ledger`. `unit` rows hold the change since the last rows of that unit; `total` and `model` rows are cumulative. Sum only `unit` rows.

| Phase | Kind | Unit | Model | Effort | Executes | Input | Cache read | Cache write | Output | Cost eq | Wall s | Tool calls | Rebuilds | Review rounds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| M3 | unit | orchestrator | sonnet-5-5 | high | self | 648 | 19810258 | 1220523 | 70080 | 4773120 | 655369 | 205 | 14 | - |
| M3 | unit | Tasks 1736 [a0a2c0] | opus-5-5 | high | unit | 88 | 3860232 | 123371 | 43319 | 756920 | 519 | 62 | 0 | - |
| M3 | unit | Review plan 1736 round 1 [a0e621] | opus-5-5 | high | unit | 40 | 1041058 | 68172 | 10548 | 242101 | 98 | 28 | 0 | - |
| M3 | unit | Tasks 1736 part 2 [a11e09] | opus-5-5 | high | unit | 36 | 808323 | 57354 | 8347 | 194296 | 164 | 20 | 0 | - |
| M3 | unit | Review B M1 r2 1736 [a14f89] | sonnet-5-5 | high | unit | 6 | 49659 | 21722 | 830 | 36274 | 9 | 3 | 0 | - |
| M3 | unit | Review Plan round 4 1736 [a1c92c] | sonnet-5-5 | high | unit | 8 | 83570 | 29184 | 1368 | 51685 | 13 | 4 | 0 | - |
| M3 | unit | Review plan 1736 round 2 [a294c0] | sonnet-5-5 | high | unit | 8 | 84525 | 26285 | 1479 | 48712 | 13 | 4 | 0 | - |
| M3 | unit | Review spec 1736 round 2 [a2d672] | sonnet-5-5 | high | unit | 8 | 82044 | 24942 | 2797 | 53375 | 26 | 5 | 0 | - |
| M3 | unit | Review plan 1736 round 3 [a32f80] | sonnet-5-5 | high | unit | 8 | 82203 | 26336 | 1222 | 47258 | 12 | 4 | 0 | - |
| M3 | unit | Review spec 1736 [a418f7] | opus-5-5 | high | unit | 14 | 186963 | 33771 | 5955 | 90699 | 54 | 13 | 0 | - |
| M3 | unit | Milestone M1 1736 [a5ebe2] | opus-5-5 | high | unit | 106 | 5039059 | 149820 | 33586 | 859217 | 486 | 71 | 0 | - |
| M3 | unit | Milestone M1 1736 part 2 [a801f8] | opus-5-5 | high | unit | 146 | 6902118 | 123275 | 37361 | 1031257 | 5419 | 94 | 0 | - |
| M3 | unit | Review B M1 1736 [a92ad5] | sonnet-5-5 | high | unit | 8 | 99041 | 40806 | 2455 | 73195 | 21 | 5 | 0 | - |
| M3 | unit | Map client write controls [a9ac6b] | haiku-5-5 | high | unit | 20 | 361412 | 56308 | 11113 | 162111 | 58 | 11 | 0 | - |
| M3 | unit | Milestone M1 1736 part 3 [a9bd90] | opus-5-5 | high | unit | 202 | 9851043 | 146168 | 41526 | 1375646 | 5037 | 111 | 0 | - |
| M3 | unit | skill:code-review [aa76d8] | opus-5-5 | high | unit | 52 | 1792475 | 93667 | 15086 | 371813 | 146 | 26 | 0 | - |
| M3 | unit | Plan 1736 [aad5d9] | opus-5-5 | high | unit | 4 | 26868 | 16492 | 840 | 27506 | 7 | 6 | 0 | - |
| M3 | unit | general-purpose [ab2a13] | sonnet-5-5 | high | unit | 10 | 191687 | 63076 | 9278 | 144414 | 70 | 7 | 0 | - |
| M3 | unit | skill:code-review [ac1a35] | opus-5-5 | high | unit | 46 | 1401503 | 86051 | 16113 | 328325 | 158 | 22 | 0 | - |
| M3 | unit | Plan 1736 part 2 [ac7d1a] | opus-5-5 | high | unit | 102 | 4463270 | 129120 | 36821 | 791934 | 447 | 56 | 0 | - |
| M3 | unit | Clarify 1736 [ad2e98] | sonnet-5-5 | high | unit | 14 | 173351 | 27042 | 2894 | 65622 | 31 | 10 | 0 | - |
| M3 | unit | Spec 1736 [ad61aa] | sonnet-5-5 | high | unit | 44 | 840819 | 52958 | 13416 | 217403 | 218 | 21 | 0 | - |
| M3 | unit | Review tasks 1736 round 1 [af17e7] | opus-5-5 | high | unit | 18 | 341704 | 51424 | 8879 | 142863 | 81 | 13 | 0 | - |
| M3 | unit | Triage client-e2e-stack log [a01fbf] | sonnet-5-5 | high | unit | 8 | 79525 | 24010 | 1588 | 45913 | 17 | 5 | 0 | - |
| M3 | unit | Triage two failed CI jobs [a2616a] | sonnet-5-5 | high | unit | 8 | 87506 | 31779 | 1793 | 57447 | 19 | 4 | 0 | - |
| M3 | unit | Milestone M1 1736 part 7 [a33e81] | sonnet-5-5 | high | unit | 64 | 1371282 | 109864 | 12094 | 334992 | 1807 | 34 | 1 | - |
| M3 | unit | Milestone M1 1736 part 8 [a35f06] | sonnet-5-5 | high | unit | 30 | 439420 | 45349 | 5005 | 125683 | 99 | 16 | 0 | - |
| M3 | unit | Milestone M1 1736 part 3 [a6ff32] | sonnet-5-5 | high | unit | 58 | 1615095 | 68045 | 9620 | 294724 | 773 | 32 | 0 | - |
| M3 | unit | Milestone M1 1736 part 5 [a7c2c2] | sonnet-5-5 | high | unit | 146 | 4133397 | 212117 | 21478 | 786022 | 8655 | 69 | 2 | - |
| M3 | unit | Milestone M1 1736 part 4 [a8bc8e] | sonnet-5-5 | high | unit | 36 | 755779 | 50336 | 5221 | 164639 | 1332 | 20 | 0 | - |
| M3 | unit | Review B M1 1736 merge conformance [a90055] | sonnet-5-5 | high | unit | 18 | 243714 | 34751 | 3304 | 84348 | 723 | 9 | 0 | - |
| M3 | unit | Milestone M1 1736 part 2 [a98286] | sonnet-5-5 | high | unit | 72 | 1727583 | 129181 | 10089 | 384752 | 2424 | 37 | 1 | - |
| M3 | unit | Review A M1 1736 merge re-review [a9d410] | sonnet-5-5 | high | unit | 22 | 396943 | 44850 | 3724 | 114399 | 133 | 11 | 0 | - |
| M3 | unit | Review A M1 rebase head [aacf45] | sonnet-5-5 | high | unit | 12 | 153707 | 38245 | 2636 | 76369 | 145 | 8 | 0 | - |
| M3 | unit | Milestone M1 1736 part 6 [ab3ec8] | sonnet-5-5 | high | unit | 26 | 430611 | 34668 | 3744 | 105142 | 36 | 14 | 0 | - |
| M3 | unit | Review e2e fix diff [ab6744] | sonnet-5-5 | high | unit | 12 | 132671 | 32063 | 2762 | 67168 | 26 | 6 | 0 | - |
| M3 | unit | Review B merge resolution [ab8b64] | sonnet-5-5 | high | unit | 6 | 49699 | 27986 | 1015 | 45033 | 9 | 3 | 0 | - |
| M3 | unit | Review CI fix 2 viewer e2e [ad2f81] | sonnet-5-5 | high | unit | 6 | 53463 | 21410 | 1321 | 38720 | 15 | 3 | 0 | - |
| M3 | unit | Review B M1 rebase head [aeb4aa] | sonnet-5-5 | high | unit | 8 | 83870 | 35185 | 1562 | 60186 | 19 | 4 | 0 | - |
| M3 | unit | Review A merge resolution [af3c35] | sonnet-5-5 | high | unit | 4 | 22567 | 27401 | 877 | 40897 | 8 | 2 | 0 | - |
| M3 | unit | Review B M1 round 5 [a0c9b1] | sonnet-5-5 | high | unit | 14 | 175849 | 26262 | 1897 | 59911 | 27 | 7 | 0 | - |
| M3 | unit | M1 merge re-review (part 3) [a34390] | sonnet-5-5 | high | unit | 16 | 193847 | 38562 | 3366 | 84433 | 64 | 8 | 0 | - |
| M3 | unit | Review B M1 round 4 [a61ee8] | sonnet-5-5 | high | unit | 8 | 83997 | 23314 | 1619 | 45645 | 20 | 4 | 0 | - |
| M3 | unit | Milestone M2 1736 [a76f9c] | opus-5-5 | high | unit | 112 | 5161815 | 143511 | 30891 | 850137 | 575 | 69 | 0 | - |
| M3 | unit | Review A M1 round 5 [a7d395] | sonnet-5-5 | high | unit | 12 | 143125 | 26078 | 1802 | 55932 | 19 | 6 | 0 | - |
| M3 | unit | Review A M1 round 4 [af31ef] | sonnet-5-5 | high | unit | 10 | 120683 | 27869 | 1767 | 55750 | 19 | 5 | 0 | - |
| M3 | unit | M1 merge re-review (part 2) [af7ce0] | sonnet-5-5 | high | unit | 26 | 348718 | 76028 | 5084 | 155353 | 4344 | 14 | 1 | - |
| M3 | unit | general-purpose [a2dfe7] | opus-5-5 | high | unit | 52 | 1561946 | 80735 | 14356 | 328945 | 151 | 27 | 0 | - |
| M3 | unit | Review B M2 1736 round 2 [a559c1] | sonnet-5-5 | high | unit | 8 | 82731 | 31473 | 1188 | 53562 | 72 | 5 | 0 | - |
| M3 | unit | Review A M2 1736 [ab47db] | opus-5-5 | high | unit | 8 | 71715 | 25805 | 1660 | 47736 | 169 | 4 | 0 | - |
| M3 | unit | Review A M2 1736 round 2 [abfc71] | sonnet-5-5 | high | unit | 10 | 83730 | 32559 | 917 | 53667 | 9 | 4 | 0 | - |
| M3 | unit | Milestone M2 1736 part 2 [ae8c60] | opus-5-5 | high | unit | 142 | 6173379 | 127100 | 41285 | 982780 | 1103 | 82 | 0 | - |
| M3 | unit | Review B M2 1736 [af13ed] | sonnet-5-5 | high | unit | 12 | 184508 | 48821 | 3379 | 96384 | 94 | 6 | 0 | - |
| M3 | unit | Review A M2 PR 2586 [a15bca] | sonnet-5-5 | high | unit | 12 | 170653 | 41738 | 1589 | 77195 | 19 | 6 | 0 | - |
| M3 | unit | Re-review PR 2586 and merge [a1cd40] | sonnet-5-5 | high | unit | 94 | 2298723 | 120796 | 13051 | 446216 | 4336 | 48 | 1 | - |
| M3 | unit | Review B M3 1736 [a2998a] | sonnet-5-5 | high | unit | 24 | 473290 | 60465 | 5564 | 150754 | 55 | 15 | 0 | - |
| M3 | unit | Review A M3 1736 round 2 [a3efdb] | sonnet-5-5 | high | unit | 18 | 275884 | 40699 | 3428 | 95620 | 46 | 9 | 0 | - |
| M3 | unit | Review B M2 PR 2586 [a4dfaf] | sonnet-5-5 | high | unit | 16 | 281521 | 49359 | 3535 | 107542 | 60 | 8 | 0 | - |
| M3 | unit | Review A M3 1736 [a4f2b0] | opus-5-5 | high | unit | 8 | 74821 | 28868 | 2274 | 54945 | 123 | 4 | 0 | - |
| M3 | unit | Milestone M3 1736 part 2 [a55bd5] | sonnet-5-5 | high | unit | 50 | 1505739 | 87183 | 18498 | 352093 | 365 | 27 | 0 | - |
| M3 | unit | general-purpose [aa74b9] | opus-5-5 | high | unit | 28 | 637532 | 72352 | 10668 | 207561 | 102 | 14 | 0 | - |
| M3 | unit | Review B M3 1736 round 2 [ab8a6d] | sonnet-5-5 | high | unit | 12 | 175148 | 43716 | 3504 | 89692 | 44 | 7 | 0 | - |
| M3 | unit | Milestone M3 1736 [acf126] | sonnet-5-5 | high | unit | 132 | 7038716 | 159327 | 42945 | 1117887 | 1010 | 73 | 0 | - |
| M3 | unit | Re-review merge of main PR 2586 [ada959] | sonnet-5-5 | high | unit | 4 | 28818 | 19107 | 817 | 30855 | 8 | 2 | 0 | - |
| M3 | total | run | - | - | - | 3000 | 96696905 | 5066834 | 678230 | 20312775 | 697530 | 1532 | 20 | 37 |
| M3 | model | model:haiku-5-5 | haiku-5-5 | - | - | 20 | 361412 | 56308 | 11113 | 162111 | 58 | 11 | 0 | - |
| M3 | model | model:opus-5-5 | opus-5-5 | - | - | 1204 | 49395824 | 1557056 | 359515 | 8684681 | 14839 | 722 | 0 | - |
| M3 | model | model:sonnet-5-5 | sonnet-5-5 | - | - | 1776 | 46939669 | 3453470 | 307602 | 11465983 | 682633 | 799 | 20 | - |
| close | unit | orchestrator | sonnet-5-5 | medium | self | 20 | 492303 | 5984 | 1669 | 69563 | 6416 | 5 | 0 | - |
| close | unit | general-purpose [a03388] | sonnet-5-5 | medium | unit | 74 | 3000779 | 107173 | 21232 | 540278 | 2578 | 38 | 0 | - |
| close | unit | TDD verify 1736 [a0715c] | sonnet-5-5 | medium | unit | 4 | 5109 | 42689 | 1189 | 59821 | 2588 | 2 | 0 | - |
| close | unit | Client TDD remediation T033 T034 [a2bd2f] | sonnet-5-5 | medium | unit | 28 | 424890 | 34895 | 6207 | 117171 | 114 | 14 | 0 | - |
| close | unit | Milestone M3 1736 part 2 [a55bd5] | sonnet-5-5 | medium | unit | 4 | 189436 | 1503 | 963 | 25641 | 17 | 2 | 0 | - |
| close | unit | Rust TDD remediation T035 T036 [a6df6d] | sonnet-5-5 | medium | unit | 28 | 417140 | 34174 | 6652 | 117719 | 1359 | 15 | 0 | - |
| close | unit | Milestone M3 1736 [acf126] | sonnet-5-5 | medium | unit | 8 | 166637 | 166730 | 712 | 228645 | 1213 | 1 | 1 | - |
| close | unit | Close 1736 [ae45aa] | sonnet-5-5 | medium | unit | 48 | 1115273 | 222802 | 11319 | 446673 | 5364 | 26 | 3 | - |
| close | unit | Review close 1736 [ae78b4] | sonnet-5-5 | medium | unit | 16 | 242332 | 40973 | 3628 | 93605 | 513 | 9 | 0 | - |
| close | total | run | - | - | - | 3230 | 102750804 | 5723757 | 731801 | 22011891 | 717692 | 1644 | 24 | 37 |
| close | model | model:haiku-5-5 | haiku-5-5 | - | - | 20 | 361412 | 56308 | 11113 | 162111 | 58 | 11 | 0 | - |
| close | model | model:opus-5-5 | opus-5-5 | - | - | 1204 | 49395824 | 1557056 | 359515 | 8684681 | 14839 | 722 | 0 | - |
| close | model | model:sonnet-5-5 | sonnet-5-5 | - | - | 2006 | 52993568 | 4110393 | 361173 | 13165099 | 702795 | 911 | 24 | - |
