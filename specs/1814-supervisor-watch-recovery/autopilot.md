# Autopilot ledger — #1814 supervisor-watch-recovery

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: autopilot supervisor M3: watch loop with automatic recovery of dead and stuck sessions (issue #1814); labels: enhancement, in-progress, flow:feature
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #1814
- **Worktree branch**: claude/project-thread-bx59ht
- **Started**: 2026-12-04
- **Phase**: M2 implemented, review A and B pending (orchestrator dispatches)
- **Next step**: reviews A and B of M2, then merge; then M3 (T017–T023)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2148 | design (spec, plan, tasks) | merged | dff2f011c |
| #2149 | M1 pure classifier (T001–T008) | merged | 87950d70e |
| #2151 | M2 ladder, record, escalation (T009–T016) | merged | c8b24703f |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| 1 | tasks | analyze F1 (death re-arm), F2 (idle episode vs own input) | F1: `recovered` after `dead-cap` records a `restart` row; F2: idle episode start = last_activity minus 60 s; F3-F7, F9, F10 fixed in spec/contract/tasks; F8, F11-F13 left (notes) | agent | speckit-analyze |
| M1 | T001–T008 | full | Pure classifier (`recover limits`, `recover classify`, stateless rules) | #2149 | merged |
| M2 | T009–T016 | full | Ladder over Interventions rows, `recover record`, escalated marker, escalation text | pending | implemented, in review |
| M3 | T017–T023 | full | Skill and docs, Watcher on every wake, quickstart fixture run | - | planned |

## Decisions

- Clarify: both markers resolved from the repo (session_row has no context size or activity time: clear-resume and idle detection dormant until reported; defaults 2 restarts and 30 min kept, overridable). No escalation.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 | spec | 5c8134755fef1065cfca68027638992d03f864aa | 0efe05be41905512a43f8a2398284c4a868e84b8:35f343d129dec4f7a292fdc5f6df37931876132f | CHANGES: 4 MAJOR 2 MINOR (fixed) |
| Spec review | 2 | spec | a6da7e9ba8b152748137194101180adb1e8bae68 | fe5e89cbb00a3a16d5a08a663948d2fc841005f3:0ebff1e3d750f50c5ab3b43b75a14fa9e26e7d2c | CLEAN: 2 MINOR (fixed, prose only) |
| Plan review | 1 | plan | 7d2dbcbbbe879087c9a8c2c1470b37b57bca8e05 | 111576dd09c7f07540d96cb61a179bc6161f686b:da10929174b0657b1922828f5ae7406c0e1397d2 | CHANGES: 1 MEDIUM 1 LOW (fixed) |
| Plan review | 2 | plan fix diff | 492af74c14b5216c45bbb5616035806e2ef3a512 | 232b188e309d621fddeefb884ec971dbf96cfbe4:7d2dbcbbbe879087c9a8c2c1470b37b57bca8e05 | CLEAN: 2 MINOR (fixed, prose only) |
| Tasks review | 1 | tasks | aa4ea4a50841252aff523b2b9cd52375616098bd | 2882ea3564c351a6d0da526970bbf1861d5ef47c:aa4ea4a50841252aff523b2b9cd52375616098bd | pending |
| Tasks review | 1 | tasks | a8878db218e1ff3c725b5e42fd72465f2ff88966 | 2882ea3564c351a6d0da526970bbf1861d5ef47c:aa4ea4a50841252aff523b2b9cd52375616098bd | CLEAN: 3 MINOR (fixed, prose only) |
| Review A | 1 | 2149 | 0317e40a9cbe08f4ca7cf3cef68b3c9937e4263f | 2f6c1b876136fe8268363b362e9c3c6655dbb12a:0317e40a9cbe08f4ca7cf3cef68b3c9937e4263f | CLEAN |
| Review B | 1 | 2149 | 0317e40a9cbe08f4ca7cf3cef68b3c9937e4263f | 2f6c1b876136fe8268363b362e9c3c6655dbb12a:0317e40a9cbe08f4ca7cf3cef68b3c9937e4263f | CLEAN |
| Review A | 1 | M2 | 286840c2c17499924e8a2e9381146410ec772002 | 1de14556f7884f89c6e5818182be8895d2d351a9:088525a5c03acbf9c576c2a6e3754d82f27d4cf2 | CLEAN: 2 MINOR (1 fixed, 1 declined) |
| Review B | 1 | M2 | 286840c2c17499924e8a2e9381146410ec772002 | 1de14556f7884f89c6e5818182be8895d2d351a9:088525a5c03acbf9c576c2a6e3754d82f27d4cf2 | CHANGES: 2 MAJOR (fixed: drift-M2.md, cycle-log.md) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | A | F1 idle episode start ignores `since` | For a running run `since` is the run start, not progress; using it broke the idle-within-60 s contract test |

## Handover

M1 (PR #2149) squash-merged as 87950d70e (2026-12-04), reviews A and B clean, CI green. Next: Milestone M2 (T009–T016), then M3, close. M1 left `recover record` and `recover escalation` stubbed (exit 2) for M2. Branch claude/project-thread-bx59ht, merge main in before starting. jaro approved merging each PR on green CI. Cloud: no mise, gate.sh stops at missing cargo-nextest, gh REST only (ccr/ready_for_review, PUT pulls/N/merge squash), never rebase or force-push, orchestrator dispatches reviewers (units have no Agent tool), record verdicts with record-verdict.sh before merge.

M2 (PR #2151) squash-merged as c8b24703f (2026-12-04), reviews A and B done, CI green. Next: Milestone M3 (T017–T023), then close. Same cloud rules as above. Branch claude/project-thread-kymhvk.

## Open escalation

None.

## Follow-ups not done

None.
