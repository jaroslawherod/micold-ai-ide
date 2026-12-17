# Autopilot ledger — #2051 agents-m1-control-site-and-customer-edge

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2051 "Agents M1: Control site and customer edge" (body in the run prompt; part of #2046). labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2051
- **Worktree branch**: feat/2051_agents-m1-control-site-and-customer-edge
- **Started**: 2026-12-11
- **Phase**: milestone
- **Next step**: M2 PR open; orchestrator waits on CI and merges

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2360 | Design | merged | c11196feb13a1a0f67cf6b72b6cb9dcfb1e8a9ff |
| #2526 | M1 | merged | 85d8436aa0c25c31116b6a5f42faad7b8d5fdc0e |
| #2663 | M2 | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | Edge installs and shows Online | #… | PR open |
| M2 | T020–T026 | full | Sessions use edge MCP servers | #2663 | PR open |
| M3 | T027–T036 | full | Guided sign-in, token in memory only | #… | pending |
| M4 | T037–T039 | full | Daemon CLI traffic defaults | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | tasks | Split M1 (19 tasks incl. Setup/Foundational)? | Kept whole: the chart-only half has no observable deliverable (nothing Online), and the enrollment/controller/link half needs the chart for its e2e | agent-resolved | milestones.md rule 3 |
| D2 | milestone | Fifth M1 unit part beyond the four-part cap? | Yes, one last part to fix diff coverage; no sixth | decided by user | owner approved fifth M1 unit part, 2026-12-14 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Tasks review | 1 | tasks | 11b2a1874bfd1e213570de6132a31cc21460a9c3 | c7e3b2b9a5b58bcf7b138ae296ad8f963d007d70:2715a6970d1803cff0c3dbc78f9d082c75aaba39 | CHANGES: 4 MAJOR fixed (F1 daemon signal test split, F2 e2e target, F3 T010, F4 declined D1) |
| Spec review | 1 | spec | 57cec5d4fa08c417568f7de4cf4cde2533e3f42d | 6bc706ec60b39bd755813eeebc96514c68ad86af:7b222c32a92daa24ea680f617b8217018c7f3b71 | CHANGES: 2 MAJOR fixed, prose only (F1 scope, F2 folded into FR-012) |
| plan | 3 | design | 8acea3fdc580a1836d92e14b51055dd4d0738a51 | a64edf6a972517de0b2a4ce6e6896f56861dab44:5ce086627a93354703737698a2e2b6408c570625 | CLEAN |
| Tasks review | 2 | tasks | 2aefad5fc383a1850582814e227a606321daa754 | c7e3b2b9a5b58bcf7b138ae296ad8f963d007d70:2715a6970d1803cff0c3dbc78f9d082c75aaba39 | CLEAN |
| Design review | 4 | design | 0af871fd7aa64bd5264095197e14b981c46f50a2 | 457c280abac87c6203dd44dfe974c6ad9cfa57d9:0af871fd7aa64bd5264095197e14b981c46f50a2 | CLEAN |
| plan | 4 | design | 0af871fd7aa64bd5264095197e14b981c46f50a2 | 457c280abac87c6203dd44dfe974c6ad9cfa57d9:0af871fd7aa64bd5264095197e14b981c46f50a2 | CLEAN |
| Review A (correctness) | 2 | 2526 | b6df290be7b751415eb4b8147a88550590efc9f7 | 43ae810ef15b3bf36d17daab0a8bf2c8bd3d5cac:45fa623e7b639adab0ff482146b265bad874e93d | CLEAN: 2 MINOR (link-removal limit, unreadable cert loop) left |
| Review B (conformance) | 2 | 2526 | b6df290be7b751415eb4b8147a88550590efc9f7 | 43ae810ef15b3bf36d17daab0a8bf2c8bd3d5cac:45fa623e7b639adab0ff482146b265bad874e93d | CLEAN: 2 MINOR (T013 wording fixed prose only; kind/helm unrun here) |
| Review A (correctness) | 3 | 2526 | d5c65a9b3bbeedd0455e0d23c3ad476e1d26149e | 9750b5939602b97d257bb052be716a712c21071e:441ec6efddfbd4ad0663c24b50f4ade76430148d | CLEAN: 1 MINOR (silent open link stays Online) accepted |
| Review B (conformance) | 3 | 2526 | d5c65a9b3bbeedd0455e0d23c3ad476e1d26149e | 9750b5939602b97d257bb052be716a712c21071e:441ec6efddfbd4ad0663c24b50f4ade76430148d | CLEAN: 1 MINOR fixed, prose only (drift-M1.md); kind/helm unrun here |
| Review A (correctness) | 4 | 2526 | 32a160327c256a02728f46788b86f50cc8778649 | ea782f764cd0715a18ff774640628db7cc2e8d8c:03450737b9c544d9c9e1c8fe92cd918f22211e05 | CLEAN: round 4 on merges and coverage tests, no findings |
| Review B (conformance) | 4 | 2526 | 32a160327c256a02728f46788b86f50cc8778649 | ea782f764cd0715a18ff774640628db7cc2e8d8c:03450737b9c544d9c9e1c8fe92cd918f22211e05 | CLEAN: 1 MAJOR fixed prose only (edge_cli.rs and stubs recorded in drift-M1.md), 1 MINOR fixed |
| Review A (correctness) | 1 | M2 | 304caf39bb9a1f8f9bf3e549299a306463b02d62 | 1b6e19ebc3163bc314f515a6e89d87078bc9a0e1:304caf39bb9a1f8f9bf3e549299a306463b02d62 | CHANGES: 8 MAJOR +1 more; F1 F2 F3 F5 F8 fixed, F4 growth fixed (rest declined), F6 F7 deferred |
| Review A (correctness) | 2 | M2 | 807ebfce10af1721e6964105a6731e5e83fa732f | 499d10d64e770ab6ef131ec240afdcbd2e0ab405:d7a424e8e3c956ad62e8db45f3835706c8eed948 | CLEAN: round 1 fixes hold (scoped, sonnet) |
| Review B (conformance) | 1 | M2 | 807ebfce10af1721e6964105a6731e5e83fa732f | 499d10d64e770ab6ef131ec240afdcbd2e0ab405:d7a424e8e3c956ad62e8db45f3835706c8eed948 | CHANGES: F1 plan drift (drift-M2.md written), F2 no M2 cycle log (added, tests-after recorded) |
| Review A (correctness) | 3 (full, after +1 more) | M2 | 807ebfce10af1721e6964105a6731e5e83fa732f | c7d809c226adbe43ba1b753197eac4e465917bd2:807ebfce10af1721e6964105a6731e5e83fa732f | CHANGES: F1 MAJOR shared upstream session reuses callers' JSON-RPC ids: fixed (edge rewrites ids); F2 F3 MINOR: follow-ups |
| Review B (conformance) | 2 | M2 | 807ebfce10af1721e6964105a6731e5e83fa732f | c7d809c226adbe43ba1b753197eac4e465917bd2:807ebfce10af1721e6964105a6731e5e83fa732f | CHANGES: F1 drift-M2 paths not matched by plan-drift.sh: fixed (no plan drift); F2 MINOR mutation check: follow-up |
| Review A (correctness) | 4 | M2 | 342511a98d2e6fc203eb829fd8d3cfb0dac259e1 | 43741bd14e7fc4ffc385918d4e71d3e877fd18cc:342511a98d2e6fc203eb829fd8d3cfb0dac259e1 | CLEAN: id rewrite holds; 1 MINOR (batch arrays) follow-up |
| Review B (conformance) | 3 | M2 | 342511a98d2e6fc203eb829fd8d3cfb0dac259e1 | 43741bd14e7fc4ffc385918d4e71d3e877fd18cc:342511a98d2e6fc203eb829fd8d3cfb0dac259e1 | CLEAN: no plan drift for M2, edge::upstream 5 passed |
| Review A (correctness) | 5 | M2 #2663 | 3c3cd1f6e700c370dd2903fc5f1fc0321d0b7074 | 3efabda9fc97d0bec9116bcf5d6548605cf7b83e:3c3cd1f6e700c370dd2903fc5f1fc0321d0b7074 | CLEAN: re-review of merge b2daf27c3 since 342511a98: no code changed (only specs/2657 and feature.json from main) |
| Review B (conformance) | 4 | M2 #2663 | 3c3cd1f6e700c370dd2903fc5f1fc0321d0b7074 | 3efabda9fc97d0bec9116bcf5d6548605cf7b83e:3c3cd1f6e700c370dd2903fc5f1fc0321d0b7074 | CLEAN: re-review of merge b2daf27c3 since 342511a98: no code or M2 spec change |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | Tasks review 1 | F4 M1 too large | see D1: chart-only half has no observable deliverable |
| M2 | Review A 1 | F4 every location hold sends a WorkOrder once an edge exists | intended: a session's order carries its edge grants (FR-006); the unbounded growth is fixed (a re-sent order replaces the task's grants) |
| M2 | Review A 1 | F6 loopback default edge MCP base URL | research R4: M2 serves daemons that reach the orchestrator API (the chart's sidecar daemons share its pod and loopback); pod-mode daemons need a reachable URL and a network policy rule: follow-up |
| M2 | Review A 1 | F7 grants in memory are lost on an orchestrator restart | research R4 keeps grants with the task in memory; re-minting on relink needs a hand-over path for running tasks: follow-up |

## Tasks

| Task | State | Assignee | Model, effort | Gates run | Gates excluded |
|---|---|---|---|---|---|
| T020–T024 | done | milestone unit | opus, high | scoped-gate at 342511a98 (workspace scope after the main merge): fmt, clippy green; tests green except two host-environment failures outside the diff (`terminal_history_store` 0700 check under a setgid /tmp, rerun green with a plain TMPDIR; `git_credential` get-without-file reads the host's credential file); `edge::upstream` units, `edge_mcp_proxy`, `edge_relay` green | kind e2e: on demand only (#2475); full gate: CI |
| T025 | done (partial, see follow-up) | milestone unit | opus, high | `cargo check -p micold-e2e --tests` green | kind run: on demand only (#2475) |
| T026 | done | milestone unit | opus, high | `scripts/check-doc-set-complete.sh` | test: docs only |

## Handover

None.

## Open escalation

- **Category**: 5 Non-convergence (CI red on a test this flow does not own)
- **Question**: PR #2663's kind `tokens` job fails `restart::shutdown::a_sigterm_drains_the_orchestrator_and_a_second_one_changes_nothing`, a flake main shows too; re-run the job and fix the flake in its own bug flow, or fix it on this branch?
- **Options**:
  1. Re-run and fix separately (Recommended) — re-run job 154218611073 of run 50016055701 until green and merge #2663; open a bug for the race and run it as its own bug flow.
  2. Fix on this branch — serialise the two `restart::shutdown` tests (one lock, or `--test-threads=1` for the suite) in #2663; it touches #1742's test, outside this flow's ownership.
  3. Wait for main — hold #2663 until someone else fixes the flake on main.
- **Recommended**: Re-run and fix separately — no M2 code is involved, the same code passed this job at 3c3cd1f6e (run 50010829307), and the fix belongs to the test's owner.
- **Evidence**: The assertion (shutdown.rs:150) failed on `kubectl logs --previous` returning `unable to retrieve container logs for containerd://…`, not on a missing drain line. Main run 50007747429 (9e9aac255, a docs-only design PR, job 154153358269) failed the same test with the same message at 08:33:15. The two `restart::shutdown` tests run in parallel against the one orchestrator pod: `a_deleted_pod_tells_the_client_…` deletes the pod while `a_sigterm_drains_…` reads the previous container's log, so that container is gone with the pod. d4246adae differs from the green 3c3cd1f6e only in this ledger.
- **Banner**: sent 2026-12-17

## Follow-ups not done

- M2 T025: the kind `edge/mcp.rs` test makes no proxied MCP call (pods listed via Kubernetes MCP, Grafana call, a call failing and recovering across a link drop). No e2e path mints an edge `UpstreamGrant` without a session running a task; covered over a real link by `edge_mcp_proxy`/`edge_relay`. Needs a kind session with a work order.
- M2: edge grants are minted for `ServerName::ALL`, not from the `Edge.spec.servers` the edge announced; mint only the announced servers.
- M2 Review A F6: `MICOLD_EDGE_MCP_URL` defaults to the orchestrator's loopback; daemons in their own pods (`daemons.mode: pod`, #2456) need the chart to set a cluster-local API URL and a network policy rule letting daemon pods reach it.
- M2 Review A F7: edge grants live in the orchestrator's memory; after its restart running tasks get 401 on `/v1/edge-mcp/…` until their next order, and an edge registered after an order was built is not granted to running tasks. Re-mint and hand over on relink, or persist with the task book.
- M2 Review A full round F2 (MINOR): an edge `Cancel` aborts only the async wrapper; the `spawn_blocking` HTTP call runs on to its deadline, and `running` is keyed by `call_id` alone across links (a stale call can remove a new call's abort handle after an orchestrator restart).
- M2 Review A full round F3 (MINOR): `EdgeProxy.sessions` grows with every `initialize` and is not tied to the creating bearer; drop a task's sessions in `revoke_task` and accept requests only from the session's bearer.
- M2 Review B F2 (MINOR): mutation check of the M2 tests written after the code (`edge_mcp_proxy`, `edge_relay`, task-book end hook), recorded in `tdd/cycle-log.md`.
- M2 Review A round 4 (MINOR): a JSON-RPC batch array goes upstream with its callers' ids unchanged; reject batches or rewrite each element's id.
- M2 (optional): regression test for the link.rs certificate-expiry deadline fix (cert expires while frames keep arriving); unit tests for `frame_handler` Cancel.

- Plan review: round 1 opus CHANGES (3 MAJOR), round 2 sonnet CHANGES (2 MAJOR), round 3 sonnet CLEAN; all fixed. Snapshot a64edf6a:5ce08662.
