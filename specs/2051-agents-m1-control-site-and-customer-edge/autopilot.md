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
- **Phase**: tasks
- **Next step**: wait CI on #2526, merge, then M2

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2360 | Design | merged | c11196feb13a1a0f67cf6b72b6cb9dcfb1e8a9ff |
| #2526 | M1 | open | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | Edge installs and shows Online | #… | PR open |
| M2 | T020–T026 | full | Sessions use edge MCP servers | #… | in progress (handover) |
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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | Tasks review 1 | F4 M1 too large | see D1: chart-only half has no observable deliverable |

## Handover

Unit 2 of M2 (context cap reached). Previous PR #2526 merged at 85d8436aa0c25c31116b6a5f42faad7b8d5fdc0e. No M2 PR yet. Phase: implement; T020-T024, T026 ticked; T025 written, not ticked (see 2).
Done in unit 2 (committed): T020 `tests/edge_mcp_proxy.rs` (3 tests) and T021 `tests/edge_relay.rs` (1 test), shared rig `tests/edge_mcp/rig.rs` (real link via `steady_link` + `frame_handler`, fake MCP server, endpoint on a real port); `enroll_bound`/`edge_announcement` moved to `tests/link_cert/support.rs`; both `[[test]]` in Cargo.toml. All green with edge_enroll (`cargo test -p micold-daemon --test edge_mcp_proxy --test edge_relay --test edge_enroll`). Bug found and fixed by T020: the `Edge` stayed online until the link's silence deadline after a drop; `EdgeLinkGuard::went_offline()` now runs in link.rs `end`. Chart `mcp.callTimeoutSeconds` (values, schema, configmap `MICOLD_EDGE_CALL_TIMEOUT_SECONDS`). T026 docs section in docs/user-guide/edge.md. T025 `crates/micold-e2e/tests/edge/mcp.rs` (+ `mod mcp;`; online.rs helpers now `pub(crate)`): RBAC can-i read/no write/namespace scope, read-only flags on both servers, orchestrator restart -> edge links again.
Next steps:
1. Confirm `cargo check -p micold-e2e --tests` (was queued in /tmp/claude-2051-t3.log, `E2E_EXIT`); fix if red.
2. T025 gap: the kind test does not make a proxied MCP call (pods listed / Grafana call through the link, link-drop recovery of a call): no e2e path mints a grant without a session running a task. Either add it (session + work order in kind) or tick T025 and record it under Follow-ups; say so in the PR body.
3. Optional (handover 1 item 4): regression test for the link.rs cert-expiry fix (cert expires while frames keep arriving); unit tests for `frame_handler` Cancel.
4. Known gap from unit 1: grants minted for `ServerName::ALL`, not from `Edge.spec.servers`: record as follow-up.
5. Ledger *Tasks* rows/gates, `scoped-gate.sh`, Review A (code-review high) and B, record-verdict, push, open PR "feat(2051): proxy edge MCP servers to control-site sessions (#2051)" ending `Refs #2051`.

## Open escalation

None.

## Follow-ups not done

None.

- Plan review: round 1 opus CHANGES (3 MAJOR), round 2 sonnet CHANGES (2 MAJOR), round 3 sonnet CLEAN; all fixed. Snapshot a64edf6a:5ce08662.
