# Autopilot ledger — #2344 composer-model-effort-mode

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #2344` — Web client: composer needs model selection, effort and permission controls (follow-up of #2340, PR #2343; amends spec 2296 FR-005, touches FR-012). labels: enhancement
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2344
- **Worktree branch**: feat/2344_web-client-composer-needs-model-selection-effort
- **Started**: 2026-12-10
- **Phase**: milestone M2
- **Next step**: M2 PR open, orchestrator waits on CI and merges; then close unit (T027)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2346 | design (spec, clarify, plan, tasks) | merged | 19f824d4fe57e35923993851ce4cc4665241fd7a |
| #2372 | M1 Model chip and set_model | merged | 4edac63be7510cd92dabd9d5fb48394292644c4f |
| #2378 | M2 Effort and Mode chips | open | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T021 | full | Always-visible Model chip under the pill bar sets the session's model through the new `set_model`; session row carries `model`; user guide | #2372 | merged |
| M2 | T022–T025 | light | Model, Effort, Mode always visible under the bar; "+" menu trimmed; cross-window model test | #2378 | PR open |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Can the web client set a model without a daemon change? | Yes: add a client-API set-model request and the model on the session row; the orchestrator forwards to the daemon's existing `SetSessionModel` | agent-resolved | crates/micold-core/src/protocol/messages.rs (SetSessionModel), crates/micold-daemon/src/orchestrator/directory.rs (set_effort forwards `ClientMsg::SetSessionEffort`), packages/protocol/src/generated/client-api.ts (no set_model, no model field) |
| D2 | spec | Which models does the control offer? | Default + MODEL_SHORTCUTS (sonnet, opus, haiku) + the current non-shortcut choice; no free-form entry | agent-resolved | crates/micold-core/src/structured/model.rs (MODEL_SHORTCUTS); client API does not relay the CLI's reported models |
| D3 | clarify | Placement of the three controls | Always-visible row of three chips (Model, Effort, Mode) under the pill bar, left-aligned, wrapping at narrow widths, existing ChoiceChip look (option 1); applied to FR-002 | decided by user | specs/2296-structured-paperclip/mockups/reference-composer.png has no model/effort/mode controls; issue says the reporter supplies the design |
| D4 | tasks | How to cut milestones | M1 = Foundational (client API) + US1 (Model chip mounted in the row, effort/mode keep the menu toggle); M2 = US2 + US3. Plan's proposed API-only M1 dropped: milestones.md rule 1 (Foundational alone is never a milestone, M1 includes P1). M1 has 21 tasks (over ~10): the API foundation has no acceptance-scenario split from US1; plan.md *Milestones* updated (plan fix) | agent-resolved | .claude/skills/speckit-autopilot/tasks/milestones.md rules 1, 3; tasks.md *Milestones* |
| D5 | tasks | User input mid-run: "inspire a bit how Orca input looks like" | Recorded as a styling cue in T024 and contracts/client-ui.md *Layout*: take Orca's look where a reference is available, within theme tokens and `ChoiceChip`; placement (FR-002) unchanged; acceptance stays the existing ChoiceChip look. No Orca reference in the repo | decided by user (cue), agent-resolved (scope) | grep -rni orca docs apps specs: no composer reference |
| D6 | M1 | Full gate red locally: 90 tests fail, none in the diff's modules (process groups, file modes, gh/git shims, env forwarding), and Playwright cannot start a browser (`libglib-2.0.so.0` missing) | Host-environmental, as spec 1952 D4: fmt and clippy green, the changed crates' own tests pass (client_api, ws_structured, jest 279). CI runs the full gate and `client-e2e`; tree recorded with `Local gate: environmental failures only, full gate and client-e2e left to CI` | agent-resolved | /tmp gate.log: 0 FAIL lines match client_api, ws_structured or orchestrator; e2e.log `error while loading shared libraries: libglib-2.0.so.0` |
| D7 | M1 | Red CI on #2372 (run 48766933629): web client, diff coverage, sandbox | Fixed: `invalid_model` added to tests/i18n/refusal-reasons.test.ts; `set_model` default covered in ws_drive.rs. Sandbox `sandbox_real_limits_stop_the_session_not_the_daemon` (daemon connection closed during the 512 MiB perl alloc) not fixed: diff touches no sandbox code, main's last runs pass it, so flaky; rerun the job. Scoped gate: only the host-environmental process-group tests of D6 fail; tree recorded, full gate left to CI | agent-resolved | /tmp/ap2344/pr-2372-failed.log; main runs 48763494634, 48765051381, 48767307488 sandbox success |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | design | 1f2300ef0829864ec277448422f74fdcaf04c164 | c1a893771d203ac32adefb743b10e90f21e3213c:15522af77bf928af2aaf5807d129207271e78a6a | MINOR-ONLY 3 MINOR fixed, prose only |
| Review plan | 1 | design | d20e8f4c27886688aab2fbb02b36026d31f2e504 | 68748d34a155a74e64c2142352adcd14a95eebf4:c901b54dea334f61e08638afe7734ff10c72c83b | CHANGES 1 MAJOR 2 MINOR fixed |
| Review plan | 2 | design | d20e8f4c27886688aab2fbb02b36026d31f2e504 | 5a4360305165c05519ea075a198c47097e44548d:2915f1182cee362e7904b0434d2bc197419c539a | CLEAN 1 MINOR fixed, prose only |
| Review tasks | 1 | design | f9f1a34cd9f07437131df51f4b4edafb103d8b80 | 066b0e638a98870b036e8cdff6123c6a8b845e3c:f9f1a34cd9f07437131df51f4b4edafb103d8b80 | CHANGES 1 MAJOR (US3-2 test moved into T015/M1) 2 MINOR fixed |
| Review tasks | 2 | design | 90f63ed6d3b56bc95b7fbbfd634101a3b10a5b35 | df0c6d8d5e4329c80594e7061baeddc7da7f2d64:90f63ed6d3b56bc95b7fbbfd634101a3b10a5b35 | CLEAN |
| Review design PR | 1 | 2346 | fb54aa8dc2c0bf2f94d317584165307639fb44a4 | 5379d1649584ba27dac01f4c394528c6df0069b2:6c2fa254164e6812f5e6a2cad667ad970a4170f3 | CHANGES 1 MAJOR (M1 protocol jest Verify) fixed, 2 MINOR left |
| Review design PR | 2 | 2346 | fb54aa8dc2c0bf2f94d317584165307639fb44a4 | 4fccf14f77e81d606ad20eb47ff36807b57b0e31:fb54aa8dc2c0bf2f94d317584165307639fb44a4 | CLEAN 1 MINOR left |
| Review design PR | 3 | 2346 | 5ba82f28be43c67f5228033a75934ec13af21234 | 28c49b2499bf4dc2d4633a359dbedd9052ebc7ba:5ba82f28be43c67f5228033a75934ec13af21234 | CLEAN rebase replay, artifacts unchanged |
| Review A M1 (code-review high) | 1 | origin/main...HEAD | f02629b8b2156cb01537204dcbbd8b5abc7c78b1 | e981d94514cc5e287b5fa6b4f5e0c56d10d97356:f02629b8b2156cb01537204dcbbd8b5abc7c78b1 | 1 important (guide on deferred refusal: fixed, prose only), 4 nits (long label ellipsis, effort chip clears failure, kube doc fixed; "default" name and duplication declined) |
| Review B M1 (conformance) | 1 | M1 | f6c96f68e94b1c30af7bd0efe4b1ca8d065fe3da | 059e1e4afb057b1a7135a2d9271ad64b74e9dde6:f02629b8b2156cb01537204dcbbd8b5abc7c78b1 | MINOR-ONLY 3 MINOR: EffortChip change recorded in drift-M1.md; red not observed for characterisation tests, accepted; doc line wrapped |
| Review A M1 (code-review high) | 1 | M1 | f6c96f68e94b1c30af7bd0efe4b1ca8d065fe3da | e981d94514cc5e287b5fa6b4f5e0c56d10d97356:f02629b8b2156cb01537204dcbbd8b5abc7c78b1 | MINOR-ONLY after fixes in 732fd3e81 |
| Review A M1 red-CI fix | 1 | 2372 | fcb3cbb006c740baa138d786f38e590cb3d30f21 | 63b62bed45f5516f14943f33f2ed931691515804:09f2e9b6718c67d2a436c5a3c71bacffb04a95ae | CLEAN (refusal-reasons list, set_model default coverage) |
| Review B M1 (conformance) | 2 | M1 | 0dcd4cbf8fb8596c9f970e6429d4d58342c31fb2 | d093bbc0f406dae2a83c154f226483c513ee28a7:df383e3f35e1a42097f7711dcc60daa2b84b1024 | MINOR-ONLY after fix: 1 MAJOR (red-CI test files unrecorded in drift-M1.md) fixed, prose only; 1 MINOR (no red for list entry: CI failure is the red) accepted; Verify jest 286+323 pass, orchestrator a_sessions_model ok |
| Review A M1 (code-review high) | 2 | M1 | 0dcd4cbf8fb8596c9f970e6429d4d58342c31fb2 | 63b62bed45f5516f14943f33f2ed931691515804:09f2e9b6718c67d2a436c5a3c71bacffb04a95ae | CLEAN red-CI fix diff (refusal-reasons list, set_model default coverage); drift-M1.md rows since are docs |
| Review A M1 red-CI fix | 2 | 2372 | 0dcd4cbf8fb8596c9f970e6429d4d58342c31fb2 | 63b62bed45f5516f14943f33f2ed931691515804:09f2e9b6718c67d2a436c5a3c71bacffb04a95ae | CLEAN carried: only drift-M1.md rows added since round 1 (reviewed by Review B round 2) |
| Review A M2 (code-review high) | 1 | M2 | 4034b3a870737b1c97ca02cae951dad77660bae3 | d0e3e8c1701922833d46f50f77bed88cadd2aab9:4034b3a870737b1c97ca02cae951dad77660bae3 | MINOR-ONLY: stale comment and unused jest helper fixed |
| Review B M2 (conformance) | 1 | M2 | 4034b3a870737b1c97ca02cae951dad77660bae3 | d0e3e8c1701922833d46f50f77bed88cadd2aab9:4034b3a870737b1c97ca02cae951dad77660bae3 | CHANGES: 2 MAJOR (drift-M2.md, red evidence in cycle-log) fixed, prose/evidence only; MINOR comment fixed |
| Review B M2 (conformance) | 2 | M2 | 4034b3a870737b1c97ca02cae951dad77660bae3 | d0e3e8c1701922833d46f50f77bed88cadd2aab9:4034b3a870737b1c97ca02cae951dad77660bae3 | CLEAN: plan-drift clean, jest 153 pass; Playwright left to CI (D6/D7) |

## Declined review findings

- Review A M1 (important, code part): a busy pick the CLI refuses at the turn's end reverts the chip without a message. Declined for code: research.md *Deferred refusal* chose this (matches effort, no new wire); the user guide now says so.
- Review A M1 (nit): `set_model` with `"default"` is stored as a named model. The client sends null for Default; `ModelName` is shared with the desktop app and `default` is a CLI alias; not in M1's scope.
- Review A M1 (nit): ModelChip/EffortChip and setModel/setEffort duplication. Small and parallel by design (contracts/client-ui.md); `mise run duplication` budget is not in the gate.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Showing the CLI's own refusal text in the chips (client `ApiError` carries only a reason; plan research R3 keeps parity with effort and mode).
- Offering the CLI's runtime-reported model list in the web client (needs the list relayed through the client API).
- PR 2346 review MINORs: done in M1 (T026 test in modelChip.test.tsx; 360 px model-chip check in e2e/phone.spec.ts).
