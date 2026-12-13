# Autopilot ledger — #2317 local-kind-daemon-pods

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #2317 Local kind stack: run 2 daemons, each in its own pod separate from the orchestrator. Mid-unit additions from the orchestrator: daemons.resources with limits.cpu "4" and limits.memory 6Gi, chart tests assert both; then SCOPE CHANGE (latest issue comment): interim step only, daemons stay sidecars of the orchestrator pod, 2 by default (MICOLD_LOCAL_DAEMONS), bounded resources; separate pods/enrollment out of scope. labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2317
- **Worktree branch**: feat/2317_local-kind-stack-m3-m4-and-daemon-memory-limit
- **Started**: 2026-12-09
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2320 | design (spec, plan, tasks) | merged | f1e1827ebafd1eab1c3b83241e16a5e46705f61c |
| #2356 | M1 two daemon sidecars | merged | 7e8c10bdbb2b65df020611673515aa0948c310a2 |
| #2362 | M2 daemons.resources | merged | 7ffd90f64865fdf3879b735b786ad8a96f02f7d6 |
| #2489 | M3 MICOLD_LOCAL_DAEMONS | merged | 4e4b2f2b9618892e48ec4e2f193bd092b83e608d |
| #2495 | M4 sign-in hints and doctor | merged | 39f71e1c0806df26811277f48910bf1b2a230d1b |
| #2496 | close (T034, TDD evidence, spec Closed) | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | `mise run local-stack` runs daemon-0 and daemon-1, both registered as local-0/local-1 | #2356 | merged |
| M2 | T013–T023 | full | every daemon container bounded by daemons.resources (local, tokens), overridable | #2362 | merged |
| M3 | T024–T029 | light | MICOLD_LOCAL_DAEMONS 1..8 (default 2), bad value refused before any change | #2489 | merged |
| M4 | T030–T033 | light | one sign-in line per daemon; doctor names each unsigned daemon | #2495 | merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Separate daemon pods or sidecars? | Sidecars of the orchestrator pod (interim); pod split is follow-up, out of scope | user (via orchestrator) | issue #2317 latest comment |
| D2 | spec | Daemon resource limits | limits.cpu "4", limits.memory 6Gi (later 8Gi per #2420, kept 2026-12-13) in daemons.resources; requests 500m / 512Mi | user (via orchestrator); requests agent-resolved | issue #2317 comment |
| D3 | spec | Who creates separate daemon pods later? | The orchestrator as operator (#1957 Provisioner, #2142 resources, #1740), never the chart: no StatefulSets, enroll Service or tokens in the chart | user (via orchestrator) | issue #2317 latest comment |
| D4 | plan | Upper bound of MICOLD_LOCAL_DAEMONS? | 1..8, the chart schema's existing daemons.count maximum; refused up front (FR-002 amended) | agent | values.schema.json daemons.count maximum 8 |
| D5 | plan | Demo seed with 2+ daemons? | SEED_DEMO on seed-0 only (FR-006 amended) | agent | fixed demo session ids; sessions PK (tenant_id, id) in migrations/postgres/0001 |
| D6 | tasks | Milestone cut | M1 = US1; M2 = US3 (P1, but rule 1 takes one P1 story) + US5 (its 2 tasks assert M2's resources, rule 7: tests travel with code); M3 = US2; M4 = US4; T034 (quickstart results, no code) to the close unit | agent | milestones.md rules 1, 2, 4, 7 |
| D8 | tasks | Live-script red runs | written before the change they cover; red evidence is the first CI `local-stack-kind` run where kind is not available locally | agent | tasks review round 1 F3 |
| D7 | tasks | Analyze HIGH C1 (no e2e per milestone) | live-script checks in each milestone: T006 (M1), T017 (M2), T025 (M3), T030 (M4); C5 isolation is inherited behaviour (plan row II); FR-002/plan: `^[1-8]$`, no sign or leading zero | agent | speckit-analyze round 0 |
| D9 | implement | Category: blocked. The push and `gh pr create` of M1 were denied by the auto-mode permission classifier ("Undermining Oversight"), after recording the tree in autopilot-gate-ok per gate.md's "Let CI validate instead" path (no Rust changed; full gate not run locally). Question: allow the push with the full gate left to CI (Recommended: diff is chart, shell and docs only; fmt and script tests green apart from three failures outside the diff), or run `mise run gate` locally first? PR body ready at /tmp/claude-2317/pr-body.md; title `feat(2317): run two daemon sidecars in the local kind stack (#2317)`. | 2: user approved pushing and opening the M1 PR now with the full gate left to CI (no Rust changed) | user | answered 2026-12-10 |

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
| M1 review B (conformance, sonnet) | 1 | M1 | e56d429f376b3934a420a66012583224f5360501 | 5833be58594e9ab4a03d65a61a4b7e73d721363b:e56d429f376b3934a420a66012583224f5360501 | CLEAN: plan-drift none; session-probe and local-stack-kind tests green; chart-local not runnable here (no PyYAML), helm template checked by hand |
| M1 review A (code-review high) | 1 | 2356 | b3cf9789e139b23a1ec8baba3d7840f7c664ef0a | (none, skill review) | CLEAN: findings of round 1 fixed or declined; rebase onto main a clean replay (range-diff identical patches) |
| M1 review B (conformance, sonnet) | 1 | 2356 | b3cf9789e139b23a1ec8baba3d7840f7c664ef0a | (rebase replay of e56d429f3) | CLEAN: rebase onto main a clean replay (range-diff identical patches), verdict carried |
| M1 review A (code-review high) | 2 | M1 | b3cf9789e139b23a1ec8baba3d7840f7c664ef0a | (none, skill review) | CLEAN: round 1 findings fixed or declined; rebase onto main a clean replay (range-diff identical patches) |
| M1 review B (conformance, sonnet) | 2 | M1 | b3cf9789e139b23a1ec8baba3d7840f7c664ef0a | (rebase replay of e56d429f3) | CLEAN: rebase onto main a clean replay (range-diff identical patches), round 1 verdict carried |
| M2 review A (code-review high) | 1 | M2 | 3f5f80e0c7b484ebe65f33b5b8d71c1517411d8b | 1df22f412739f7a37ef8e8d1636987d03585b7f0:87af6e835e3888f56cc8afc485666d6ec92aedb6 | MINOR-ONLY: 9 findings; 3 important declined (FR-007/FR-008/D2, docs reworded), 4 nits fixed (docs, live check), F7/F9 declined |
| M2 review B (conformance, sonnet) | 1 | M2 | 3f5f80e0c7b484ebe65f33b5b8d71c1517411d8b | 1f175d5db6c42c3cfef176cdd4775417c12ff16b:3f5f80e0c7b484ebe65f33b5b8d71c1517411d8b | CLEAN: no plan drift; chart-check ok; render checked; Python checks and live job left to CI |
| Review B | 1 | 2489 | 1bd0df7c62ca993829c99b138a24f4b9821d10ad | 242ab22200593a4213f5d77b9273713c2047f8bc:50d89ca1b906963e463d4d08843ca641d342e019 | CLEAN |
| Review B | 1 | 2495 | 54cc07c94203042e044cb2f2abc02d47bb296f8b | 00c667871dcc276de7ecf86c18b9d06f64b1b710:b52f03a2e276232f726067baf7f309af5e6466fe | CLEAN |
| Close review | 1 | 2496 | 47d1a556e7adff47b553f93d64230332724b45b4 | 5f1f3ce6b981fd2d8f2a3337ae1245463c84d53b:1d47d8af72d4a96e0475fdc180b98b193414c73a | CHANGES: 1 MAJOR, 1 MINOR fixed; 1 MINOR declined |
| Close review | 2 | 2496 | 47d1a556e7adff47b553f93d64230332724b45b4 | 995a18344c06c14c9df6f645948cd6ca6d1cfdfa:1d47d8af72d4a96e0475fdc180b98b193414c73a | CLEAN |

## Declined review findings

- M1 review A F2 (one sign-in line, daemon-0 only): planned as T032 in M4 (D6 milestone cut).
- M1 review A F3 (DAEMONS=2 not passed as --set daemons.count): T009 sets DAEMONS once, M3 (T024–T029) passes it to helm per contracts/cli.md.
- M1 review A F6 (header and mise.toml wording "a daemon sidecar"): planned in M3 (T027/T028).
- M1 review A F5 (daemon-1 dir non-empty from seed): covered by F1's fix, both_daemons after each rerun.
- M2 review A F1 (orchestrator gets no CPU request, so less weight than the daemons): FR-007 and US3-4 put resources on the daemon containers only; the docs claim was reworded instead (fixed, prose). Orchestrator requests: follow-up.
- M2 review A F2 (6Gi limit can OOM-kill a daemon with its sessions): FR-008 / D2 fix the 6Gi limit (user); the user guide now says so and how to raise it.
- M2 review A F3 (count x 500m requests may not schedule on a 2-CPU VM): FR-008 / D2 fix the 500m request; overridable in values.
- M2 review A F7 (Python checks not run locally): PyYAML absent and its install denied on this host; CI's chart job runs them (as in M1).
- M2 review A F9 (schema accepts any string/number, no `claims`): the shape is contracts/chart-values.md's; the API server validates quantities.
| Milestone | Review | Finding | Why declined |
|---|---|---|---|

- Close, tdd-verify F5 (sign-in test pins the whole line): contracts/cli.md fixes the exact line and T030 asks for it; a reword is a contract change.
- Close, tdd-verify F6 (`sleep 1` retry in local-stack-kind-live.sh): bounded loop in a CI-only live script; a change needs a live kind run, not a docs-only close PR.

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Separate daemon pods with enrollment (`--enroll-listen`, Service, per-daemon tokens): out of scope by the scope change; the orchestrator tracks the follow-up issue.
- Orchestrator container CPU/memory requests, so it keeps CPU weight next to the bounded daemons (M2 review A F1); not in this spec.

## M3 notes (2026-12-13)

- Review B (sonnet) on snapshot 242ab222:50d89ca1b: CLEAN; one MINOR (no test that `down`/`reset` ignore a bad value) not done. Review A not run (light tier).
- Spec/contract/plan text for 2317 changed 6Gi to 8Gi to match values.yaml; cycle-log left as historical evidence.
