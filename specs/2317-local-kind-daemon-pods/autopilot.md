# Autopilot ledger — #2317 local-kind-daemon-pods

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #2317 Local kind stack: run 2 daemons, each in its own pod separate from the orchestrator. Mid-unit additions from the orchestrator: daemons.resources with limits.cpu "4" and limits.memory 6Gi, chart tests assert both; then SCOPE CHANGE (latest issue comment): interim step only, daemons stay sidecars of the orchestrator pod, 2 by default (MICOLD_LOCAL_DAEMONS), bounded resources; separate pods/enrollment out of scope. labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2317
- **Worktree branch**: feat/2317_local-kind-stack-run-2-daemons-each-in-its-own-pod
- **Started**: 2026-12-09
- **Phase**: implement
- **Next step**: M1 verify: review B (conformance, sonnet), then gate, then PR (see Handover)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2320 | design (spec, plan, tasks) | merged | f1e1827ebafd1eab1c3b83241e16a5e46705f61c |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | `mise run local-stack` runs daemon-0 and daemon-1, both registered as local-0/local-1 | | in progress |
| M2 | T013–T023 | full | every daemon container bounded by daemons.resources (local, tokens), overridable | | pending |
| M3 | T024–T029 | light | MICOLD_LOCAL_DAEMONS 1..8 (default 2), bad value refused before any change | | pending |
| M4 | T030–T033 | light | one sign-in line per daemon; doctor names each unsigned daemon | | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Separate daemon pods or sidecars? | Sidecars of the orchestrator pod (interim); pod split is follow-up, out of scope | user (via orchestrator) | issue #2317 latest comment |
| D2 | spec | Daemon resource limits | limits.cpu "4", limits.memory 6Gi in daemons.resources; requests 500m / 512Mi | user (via orchestrator); requests agent-resolved | issue #2317 comment |
| D3 | spec | Who creates separate daemon pods later? | The orchestrator as operator (#1957 Provisioner, #2142 resources, #1740), never the chart: no StatefulSets, enroll Service or tokens in the chart | user (via orchestrator) | issue #2317 latest comment |
| D4 | plan | Upper bound of MICOLD_LOCAL_DAEMONS? | 1..8, the chart schema's existing daemons.count maximum; refused up front (FR-002 amended) | agent | values.schema.json daemons.count maximum 8 |
| D5 | plan | Demo seed with 2+ daemons? | SEED_DEMO on seed-0 only (FR-006 amended) | agent | fixed demo session ids; sessions PK (tenant_id, id) in migrations/postgres/0001 |
| D6 | tasks | Milestone cut | M1 = US1; M2 = US3 (P1, but rule 1 takes one P1 story) + US5 (its 2 tasks assert M2's resources, rule 7: tests travel with code); M3 = US2; M4 = US4; T034 (quickstart results, no code) to the close unit | agent | milestones.md rules 1, 2, 4, 7 |
| D8 | tasks | Live-script red runs | written before the change they cover; red evidence is the first CI `local-stack-kind` run where kind is not available locally | agent | tasks review round 1 F3 |
| D7 | tasks | Analyze HIGH C1 (no e2e per milestone) | live-script checks in each milestone: T006 (M1), T017 (M2), T025 (M3), T030 (M4); C5 isolation is inherited behaviour (plan row II); FR-002/plan: `^[1-8]$`, no sign or leading zero | agent | speckit-analyze round 0 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 26a3eb3df277f1a4dc5e40a81e9a3679569aa05e | 026dc8c7f43f1796859c6ee31fa84f550a7f2f3f:7e4a7ad8dd0cd67dd76cfa0c33c4e36357f5da56 | CHANGES: 1 MAJOR, 3 MINOR (all fixed) |
| Spec | 2 | spec.md fix diff | 26a3eb3df277f1a4dc5e40a81e9a3679569aa05e | 0530bf8d6662432378d6ab080604953ebe20d69a:26a3eb3df277f1a4dc5e40a81e9a3679569aa05e | CLEAN |
| Plan | 1 | plan artifacts | a00fb7e7b0f92c846bdc4e66a8fc359be9f5c25d | cb3baacf3f204c8bfeeb8ae671c49f1136cfd30a:23b5b9b909cab5633281d717bcec7ae75f6fc6c4 | CHANGES: 1 MAJOR, 1 MINOR (both fixed) |
| Plan | 2 | plan fix diff | a00fb7e7b0f92c846bdc4e66a8fc359be9f5c25d | 534048fcfcf8325c863878730e0fb55848f62936:23b5b9b909cab5633281d717bcec7ae75f6fc6c4 | CLEAN |
| Tasks | 1 | tasks.md, plan/spec analyze fixes | 700e2c1c872fbfa03349430e59d6148e616bf41f | c3017141829184b6816818568cdd9e910966f6b1:9a1326853989c28e0a517fc97f36754c61690f8d | CHANGES: 2 MAJOR, 2 MINOR (all fixed: tests/live checks moved before their changes and renumbered, M2 tier full, T019 schema reason) |
| Tasks | 2 | tasks fix diff | 700e2c1c872fbfa03349430e59d6148e616bf41f | 48f725a829414237f75d57db29bbca6d66133d4b:700e2c1c872fbfa03349430e59d6148e616bf41f | CLEAN (1 MINOR: D7 task IDs, fixed) |
| Tasks | 2 | 2320 | 700e2c1c872fbfa03349430e59d6148e616bf41f | 48f725a829414237f75d57db29bbca6d66133d4b:700e2c1c872fbfa03349430e59d6148e616bf41f | CLEAN: design PR verdict; tasks round 2 covered the final spec/plan/tasks, head differs only in ledger since |
| Tasks | 3 | 2320 | 5d3221460b5dac19e058aa6c6eecc59670eac842 | 700e2c1c872fbfa03349430e59d6148e616bf41f:5d3221460b5dac19e058aa6c6eecc59670eac842 | CLEAN: rebase onto main, feature.json conflict resolved, design content unchanged |
| M1 review A (code-review high) | 1 | M1 diff | 016feb18d | (none, skill review) | 6 findings: F1, F4 fixed; F2, F3, F5, F6 declined |

## Declined review findings

- M1 review A F2 (one sign-in line, daemon-0 only): planned as T032 in M4 (D6 milestone cut).
- M1 review A F3 (DAEMONS=2 not passed as --set daemons.count): T009 sets DAEMONS once, M3 (T024–T029) passes it to helm per contracts/cli.md.
- M1 review A F6 (header and mise.toml wording "a daemon sidecar"): planned in M3 (T027/T028).
- M1 review A F5 (daemon-1 dir non-empty from seed): covered by F1's fix, both_daemons after each rerun.
| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

Milestone unit M1, handed over at the 150k cap. Done: T001–T012 implemented and ticked (commits 016feb18d, review A fixes in the next commit); tdd/cycle-log.md; drift-M1.md (plan-drift MISSING lines are cited contracts and the T001 baseline test). Review A (high) round 1: 6 findings, F1 (live check online after each restart) and F4 (DISTINCT) fixed, F2/F3/F5/F6 declined (see Declined). Review snapshot before review B: 2b6f84220cb54b0614a496fbfdf532bd77410e18:ae21c23fadfd79d00732001bbf274fa140e10737 (take a new one, drift-M1.md and this ledger were committed after).
Environment on this host: no cargo on PATH (use PATH=$HOME/.cargo/bin:$PATH), no helm (installed to /tmp/claude-2317/bin by scripts/install-kube-tools.sh helm), no PyYAML (fetch was refused: chart-local.test.sh cannot run here, CI's chart job runs it; red evidence in cycle-log), port 8730 held and /tmp setgid (local-stack-kind.test.sh runs green via /tmp/claude-2317/kindtest.sh with TMPDIR=/tmp/claude-2317/t, 57 ok). Scoped gate (scope none: no Rust) stops at chart-local for PyYAML. A detached run of fmt plus every other scripts/tests/*.test.sh writes /tmp/claude-2317/scripts-all.log (ends GATE_EXIT=<n>).
Next: check that log; review B (conformance, sonnet); then, since no Rust changed, take gate.md's "Let CI validate instead" path (record the tree, PR body says `Local gate: scoped only, full gate left to CI` and why); PR titled `feat(2317): run two daemon sidecars in the local kind stack (#2317)`, body ends `Refs #2317`.

## Open escalation

None.

## Follow-ups not done

- Separate daemon pods with enrollment (`--enroll-listen`, Service, per-daemon tokens): out of scope by the scope change; the orchestrator tracks the follow-up issue.
