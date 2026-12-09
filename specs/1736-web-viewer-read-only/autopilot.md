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
- **Phase**: milestone M1 (implement)
- **Next step**: M1 implement T001–T015

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2313 | Design | merged | 8ef57b124df15520b94a7ff65c1afe050094e6ce |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | Server refuses viewer writes, pushes auth_ok/role_changed; first viewer.spec.ts | - | in progress |
| M2 | T016–T024 | full | Viewer's session view read only, role change live | - | pending |
| M3 | T025–T031 | full | No app-wide changing entry point for a viewer | - | pending |

US1 (16 tasks) split along its scenarios: M2 session view (scenarios 1-5), M3 remaining FR-004 entry points. US3 (browser test) has no milestone of its own: per Constitution I each milestone carries its part of `viewer.spec.ts` (analyze C1); plan *Suggested milestones*, *Constitution Check* and research R6 updated to match. T032 (quickstart results, no code) left to the close unit.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Viewer may watch terminal/setup? | No, refused; follow-up | agent-resolved | spec.md Assumptions |
| D2 | plan | How does a role change reach the client (SC-004)? | Typed `auth_ok` + new unsolicited `role_changed`, sent from `revalidate` (1 s tick, AuthEvent, per request) | agent-resolved | research.md R2 |
| D3 | plan | Viewer settings page | Whole Settings page replaced by read-only notice for viewers | agent-resolved | research.md R5 |
| D4 | tasks | Milestone without an e2e test (US3 last)? | No: viewer.spec.ts grows in each of M1-M3 (Constitution I); 3 milestones | agent-resolved | constitution I, speckit-analyze C1 |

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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| tasks | analyze | I4 contract mislabels settings writes | `update_settings`, `set_jira_token`, `set_github_token(s)`, `set_label_mapping` are `Write` in classify.rs:167-171; owner-only kinds are `SettingsWrite` and the contract says they are unchanged |
| tasks | analyze | A1 interrupt/model in FR-004 vacuous | R5 records the client has no such control; SC-001 asserts their absence, which still holds if one is added later |
| tasks | analyze | U2 whole Settings page replaced loses preferences | Decision D3 (plan review): nearly every section writes; per-form gating is a follow-up |
| tasks | analyze | U5/U6 old client spurious writes, stale-UI error surface | M1 e2e (T011) covers the stale UI's refusal on the existing error surface |
| design | Plan r4 | F1 MINOR plan *Suggested milestones* M1 omits the user guide | Suggestions for the tasks unit only; tasks.md M1 (the binding list) carries the user guide. Editing plan.md now would stale the Tasks verdict for a MINOR |

## Handover

M1 milestone unit handed over at 154k context (build lock queue: ~15 other worktrees' cargo jobs, no
red run got the lock yet). Branch reset on origin/main 8ef57b124 (design PR #2313 merged). WIP commit
`test(1736): M1 tests first (WIP, red, not compiling)`: not pushed, no PR.

Written, no red recorded yet (record each red in `tdd/cycle-log.md`, which does not exist; there is no
`tdd/test-list.md` either, as in recent features: tasks.md drives, reds are logged per task pair):

- T001 test `auth_ok_and_role_changed_round_trip_without_an_id` in messages.rs `mod tests` (json
  round trip; red should be "a server message: unknown variant `auth_ok`"). Run first, before any
  core edit: `scripts/build-lock.sh cargo test -p micold-core --lib auth_ok_and_role_changed`
  (detached + hold.sh).
- T002 + T009 tests: `crates/micold-daemon/tests/orchestrator/ws_viewer.rs` (registered in main.rs).
  It needs, from the implementation: `micold_core::client_api::classify::sample` (move `sample`
  out of classify.rs `mod tests` to `#[cfg(any(test, feature = "test-support"))] pub fn sample`,
  daemon dev-dep already enables `test-support`), `Access::Follow`, and
  `StaticAuthenticator::set_role_unpublished(role)` (new: sets the role without publishing, for the
  request-path test (d)). `ws_auth.rs` `Real`/`real`/`redeem` made `pub(crate)` for the tick test.
  `auth_ok_names_the_signed_in_users_role` passes today (shape unchanged): characterization.
- T008 test `an_owner_and_an_operator_may_change_and_a_viewer_may_not` in authz.rs.
- T010 done in the tree: `post`, `asIdentity`, `invite`, new `setRole` in `apps/client/e2e/stack/fixtures.ts`;
  signin.spec.ts imports them. T011 written: `apps/client/e2e/stack/viewer.spec.ts` (stack with
  `idp: true` + fake-cli; owner via local link, viewer via fake GitHub; expects the composer alert
  "Only the orchestrator's owner may change this." and no "from the viewer" in the owner's transcript).
  Unverified: that the `?link=` local sign-in works on an `idp: true` stack.
- T015 done: docs/user-guide/orchestrator-mode.md *Manage people* role list.

Next: T007 test (classify `Follow` set) -> run reds (T001, T007, T008 can share one core+daemon
build once the stub symbols exist) -> T003, T004, T005 (revalidate returns `Option<Role>` changed;
send `ServerBody::RoleChanged` on tick, AuthEvent and before the reply; `Role` -> `UserRole`
mapping is the reverse of `user_ops::role_of`) -> T006 `mise run api-types` -> T012-T014 -> tick
tasks -> verify.md. No review rounds run yet.

## Open escalation

None.

## Follow-ups not done

Read-only terminal/setup view for viewers (refused for now).
