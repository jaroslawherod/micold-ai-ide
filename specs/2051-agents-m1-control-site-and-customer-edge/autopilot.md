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

Unit 1 of M2 (context cap reached). Previous PR #2526 merged at 85d8436aa0c25c31116b6a5f42faad7b8d5fdc0e; branch-start.sh done (origin/main merged). No M2 PR yet. Phase: implement, M2 tasks T020-T026 none ticked.

Done (committed as WIP, `cargo check -p micold-daemon --all-targets` was green before the last fmt):
- core: `ClientMsg::EdgeMcp{frame}` and `DaemonMsg::EdgeMcp{frame}` (messages.rs).
- `orchestrator_link/dial.rs`+`mod.rs`: `EdgeLink` hook type, `edge_frame()`, `steady_link(.., edge: Option<&EdgeLink>)`, `spawn_edge(config, announcement, hook)`.
- `orchestrator/edge_proxy.rs` (T023): `EdgeProxy` (attach/deliver/call/mint/revoke_task/serve/handle; initialize answered locally with Mcp-Session-Id; tools/list and tools/call cross the link; -32001 offline), 3 unit tests. Held by `EdgeRegistry::proxy()`; `ApiOptions.edge_mcp` set in orchestrator/mod.rs (base URL `MICOLD_EDGE_MCP_URL` else `http://127.0.0.1:<api port>`); routed in ws.rs accept loop by `edge_proxy::is_edge_path`.
- `orchestrator/link.rs`: `steady` attaches `LinkCalls` for edge links, delivers `ClientMsg::EdgeMcp`, closes (fails pending calls) in `end()`. Also the cert-expiry bug from M1 notes (c) was REAL (expiry future rebuilt per select iteration) and is fixed: one `expire` boxed future built before the loop, rebuilt after renewal. Needs a regression test (cert expires while frames/ticks keep arriving; see tests/link_renew.rs / edge_enroll.rs expired-certificate test).
- `directory.rs` (T024): `with_upstreams` now also mints one edge grant per known edge x `ServerName::ALL` per task when the daemon announced mcp-relay (existing logic renamed `with_project_upstreams`); `TaskBook::on_end` hook revokes the task's grants (wired in `Shared::new`). Known gap: servers are not read from `Edge.spec.servers` (registry holds names only); the call fails with an Upstream error if the pod lacks a server. Record as follow-up or extend `set_known`.
- `edge/upstream.rs` + `edge/mod.rs` (T022): `Upstreams` (ureq, one session per server, re-init once on 404/400/error, SSE parse), `parse_servers`, `frame_handler(upstreams) -> EdgeLink`, `EdgeArgs.upstreams` (`MICOLD_EDGE_UPSTREAMS`, already in chart configmap) and `call_timeout` (`MICOLD_EDGE_CALL_TIMEOUT_SECONDS`, default 60; chart value `mcp.callTimeoutSeconds` NOT yet rendered into the configmap/values/schema: add it).

Next steps:
1. `cargo check -p micold-daemon --all-targets`, fix anything, `cargo fmt`; check edge_cli.rs/edge tests that build `EdgeArgs` literally.
2. T020 `crates/micold-daemon/tests/edge_mcp_proxy.rs` (register as `[[test]]` in crates/micold-daemon/Cargo.toml beside edge_enroll; separate target like the other edge tests): use `link_cert/support.rs` (Ca, orchestrator, dial); move `enroll_bound` from tests/edge_enroll.rs into support.rs (pub) and reuse; link the edge with `dial::steady_link(framed, None, &mut Conns::new(), BacklogBound::default(), cert, Some(&hook))` where hook = `edge::frame_handler(Upstreams::new(parse_servers(..), timeout))`; fake MCP server on 127.0.0.1 (threads, see tests/mcp_relay.rs `fake_upstream`/`serve_one`); proxy endpoint served in the test by a TcpListener loop calling `proxy.serve(&mut stream)` then `http_min::write_reply`; grant from `proxy.mint(task, &edge, server)` (set_base_url first). Cases: list+call proxied; two concurrent calls (one slow) not mixed; link dropped (abort the steady task) with a slow call pending -> -32001 `edge "acme" is offline` within 1 s, then re-link and the next call works without new session; Mcp-Session-Id lifecycle (initialize issues, unknown id 404, DELETE then call 404); no/invalid bearer 401; revoke_task -> 401.
3. T021 `tests/edge_relay.rs`: `Relay`+`UpstreamHoldings` (pattern tests/mcp_relay.rs rig) with the minted grant against the endpoint: UpstreamGrant bearer accepted, relay name `edge-<name>-<server>`, `plan_relay` tool prefix `mcp__micold-edge-<name>-<server>__`, Mcp-Session-Id passes through the relay.
4. Regression test for the expiry fix; unit tests for `frame_handler` Cancel and `pick_event` (exists).
5. T025 `crates/micold-e2e/tests/edge/mcp.rs` + `mod mcp;` in tests/edge/main.rs (compile-only here; needs kind), per tasks.md T025 and quickstart A.3; T026 docs/user-guide/edge.md section (use, naming `edge/<n>/<s>` vs `edge-<n>-<s>` and `mcp__micold-edge-<n>-<s>__`, offline error -32001, read-only defaults, write opt-in, `MICOLD_EDGE_MCP_URL`, `MICOLD_EDGE_CALL_TIMEOUT_SECONDS`).
6. Tick T020-T026 in tasks.md, TDD cycle log if the tdd hook requires, ledger rows, `scoped-gate.sh`, Review A (code-review high) and B, record-verdict, merge origin/main, push once, open PR "feat(2051): proxy edge MCP servers to control-site sessions (#2051)" ending `Refs #2051`.

## Open escalation

None.

## Follow-ups not done

None.

- Plan review: round 1 opus CHANGES (3 MAJOR), round 2 sonnet CHANGES (2 MAJOR), round 3 sonnet CLEAN; all fixed. Snapshot a64edf6a:5ce08662.
