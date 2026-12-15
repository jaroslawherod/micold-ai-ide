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
- **Phase**: milestone M3 (review)
- **Next step**: M3 fix review round 1 findings (see Handover), round 2, PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2313 | Design | merged | 8ef57b124df15520b94a7ff65c1afe050094e6ce |
| #2331 | M1 | merged | be316f946ea3073a03b00903cdbd3659e83a2d29 |
| #2586 | M2 | merged | bb50a566cde98c3ddbe0677b0f4c0ba5ec72aa78 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | Server refuses viewer writes, pushes auth_ok/role_changed; first viewer.spec.ts | #2331 | merged |
| M2 | T016–T024 | full | Viewer's session view read only, role change live | #2586 | merged |
| M3 | T025–T031 | full | No app-wide changing entry point for a viewer | - | in review |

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
| Review A M3 (code-review high) | 1 | origin/main...HEAD | 931853c6c303d9b44b8535515e360b2ba175b883 | 18eaec4a0ddae53ae22f56e04ab444d75cdda8c6:931853c6c303d9b44b8535515e360b2ba175b883 | CHANGES (open, not yet fixed): F1 MAJOR settings.tsx Alt+N; F2 MAJOR Overview/Runs dialogs not gated; F3 MINOR Sidebar dialog state kept on demotion; F4 MINOR Settings notice shown for unknown role; F5 MINOR viewer loses existing review comments |
| Review B M3 (conformance, sonnet) | 1 | origin/main...HEAD | 931853c6c303d9b44b8535515e360b2ba175b883 | 18eaec4a0ddae53ae22f56e04ab444d75cdda8c6:931853c6c303d9b44b8535515e360b2ba175b883 | CHANGES (open, not yet fixed): F1 MAJOR settings.tsx Alt+N (same as A F1); F2 MINOR no tests for Overview/Runs/narrow FAB gates. Verify readOnly 19/19, drift ok, TDD ok |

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

## Handover

Unit over 150k after both M3 reviews returned. Done: T025-T031 implemented and ticked, committed and pushed (head 931853c6c, NO PR opened yet), client suite 225 suites / 2089 tests green, tsc and eslint clean, cycle log M3, drift-M3.md. Reviews A and B round 1 returned CHANGES, nothing fixed yet.

Next step (a fresh unit continues M3; branch-start.sh already ran, merge of main done):
1. F1 MAJOR (A and B): `apps/client/app/(app)/settings.tsx:42` registers its own `newSession` shortcut and mounts `NewSessionHost` (line 49) outside AppShell: gate with `useMayChange()` (`newSession: mayChange && online ? ... : undefined`, wrap `NewSessionHost` in `WhenMayChange`); add a viewer/owner case to `apps/client/tests/sidebar/readOnly.test.tsx` rendering the Settings route (use its `mockShortcuts.handlers.newSession` pattern), red first; add `settings.tsx` to `drift-M3.md`; add an Alt+N step on /settings to viewer.spec.ts.
2. F2 MAJOR (A): the home page's dialogs (`app/(app)/index.tsx` ~301-302: `NewSessionHost`, `AddProjectDialog`) and RunsView's `NewSessionDialog` stay mounted after a demotion: wrap in `WhenMayChange` and clear `overviewDialog` / `creating` when `mayChange` turns false.
3. Minors worth a few minutes: F3 Sidebar `setDialog(null)` on `!mayChange` (effect); F4 Settings notice only for `viewer`, not while the role is `unknown` (an owner sees it flash on load; the `?section=` scroll effect should depend on `mayChange`); B F2 tests for the Overview empty state, RunsView empty state and narrow home FAB. F5 (a viewer loses existing review comments): decline and record in Declined review findings (the task hides the review drawer and line-comment tools), or keep read-only `CommentTools` if cheap.
4. Commit the fixes, `scripts/autopilot/review-snapshot.sh`, round 2 reviews A and B on `model: "sonnet"` (fix diff: `review-snapshot.sh diff 18eaec4a0ddae53ae22f56e04ab444d75cdda8c6:931853c6c303d9b44b8535515e360b2ba175b883`), then pr.md: title `feat(1736): a viewer sees no app-wide changing entry point (#1736)`, body per the milestone layout, `Refs #1736`; `record-verdict.sh` with scope = the PR number.
Commands: `export PATH="$HOME/.local/share/mise/shims:$PATH"; cd apps/client && pnpm test -- tests/sidebar/readOnly`; `pnpm exec tsc --noEmit`; `pnpm exec eslint src app tests e2e`. Playwright cannot run on this host (libglib missing); left to CI client-e2e-stack.

## Open escalation

None.

## Follow-ups not done

Read-only terminal/setup view for viewers (refused for now).
`report_view` from a viewer marks a session read for everyone (unread/attention are not per user): scope it per user or ignore a viewer's report (review A M1).
Close a demoted user's open terminal/setup streams at the role change, not only refuse its next request (review A M1).
A viewer-specific refusal text instead of `error.forbidden` ("Only the orchestrator's owner may change this.") (review A M1).
Neutral wording, not "Needs your answer", on a permission card a viewer cannot answer (review A M2 F5).
Visual pass (`mise run client-e2e`) could not run locally: the host lacks the browsers' shared libraries (`libglib-2.0.so.0`); CI's client-e2e runs it.
