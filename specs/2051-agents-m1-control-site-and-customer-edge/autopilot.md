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
- **Next step**: wait CI, merge design PR #2360, then M1

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2360 | Design | open | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | Edge installs and shows Online | #… | in progress (handover 1) |
| M2 | T020–T026 | full | Sessions use edge MCP servers | #… | pending |
| M3 | T027–T036 | full | Guided sign-in, token in memory only | #… | pending |
| M4 | T037–T039 | full | Daemon CLI traffic defaults | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | tasks | Split M1 (19 tasks incl. Setup/Foundational)? | Kept whole: the chart-only half has no observable deliverable (nothing Online), and the enrollment/controller/link half needs the chart for its e2e | agent-resolved | milestones.md rule 3 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Tasks review | 1 | tasks | 11b2a1874bfd1e213570de6132a31cc21460a9c3 | c7e3b2b9a5b58bcf7b138ae296ad8f963d007d70:2715a6970d1803cff0c3dbc78f9d082c75aaba39 | CHANGES: 4 MAJOR fixed (F1 daemon signal test split, F2 e2e target, F3 T010, F4 declined D1) |
| Spec review | 1 | spec | 57cec5d4fa08c417568f7de4cf4cde2533e3f42d | 6bc706ec60b39bd755813eeebc96514c68ad86af:7b222c32a92daa24ea680f617b8217018c7f3b71 | CHANGES: 2 MAJOR fixed, prose only (F1 scope, F2 folded into FR-012) |
| plan | 3 | design | 8acea3fdc580a1836d92e14b51055dd4d0738a51 | a64edf6a972517de0b2a4ce6e6896f56861dab44:5ce086627a93354703737698a2e2b6408c570625 | CLEAN |
| Tasks review | 2 | tasks | 2aefad5fc383a1850582814e227a606321daa754 | c7e3b2b9a5b58bcf7b138ae296ad8f963d007d70:2715a6970d1803cff0c3dbc78f9d082c75aaba39 | CLEAN |
| Design review | 4 | design | 0af871fd7aa64bd5264095197e14b981c46f50a2 | 457c280abac87c6203dd44dfe974c6ad9cfa57d9:0af871fd7aa64bd5264095197e14b981c46f50a2 | CLEAN |
| plan | 4 | design | 0af871fd7aa64bd5264095197e14b981c46f50a2 | 457c280abac87c6203dd44dfe974c6ad9cfa57d9:0af871fd7aa64bd5264095197e14b981c46f50a2 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | Tasks review 1 | F4 M1 too large | see D1: chart-only half has no observable deliverable |

## Handover

M1 unit 1 stopped for context. Branch reset to origin/main (design PR #2360 merged, c11196feb). Uncommitted work is committed as WIP on this branch (not pushed, no PR yet).

Done (written, NOT yet verified green; core tests were still building): T001 (kube 5.3.0 + k8s-openapi 0.29.0 v1_36 in micold-daemon Cargo.toml, features client/rustls-tls/ring/runtime/derive; `cargo tree -i aws-lc-rs` and `-i openssl-sys` find nothing, so ring-only: record in research.md R1), T004/T005/T006/T008 code and unit tests in `crates/micold-core/src/edge/{mod,crd,frame}.rs` + `EDGE_MCP` in announce.rs + `pub mod edge` in lib.rs (run `scripts/build-lock.sh cargo test -p micold-core --lib edge::` and `announce`; crd.rs uses schemars openapi3 + inline_subschemas, check the structural test passes). Chart worker did T003, T007 helm part, T009, T010, T011, T018 chart part, T019 (see files: deploy/helm/micold-edge/, deploy/helm/micold/templates/edge-controller-rbac.yaml, scripts/tests/chart-edge-*.test.sh, docs/user-guide/edge.md); its tests pass with `PATH=/tmp/kt:$PATH` (helm via scripts/install-kube-tools.sh).
Facts to record in research: kubernetes-mcp-server image is `quay.io/containers/kubernetes_mcp_server` v0.2.0 (digest in chart values); grafana tag is `2.7.0` (no v). Edge chart is ONE Deployment with sidecars; controller in micold chart is opt-in `orchestrator.edgeController.enabled` (default false; e2e T018 must enable it via ci/edge-controller.yaml). Edge container runs `/micold-daemon edge --token-file=/etc/micold/enroll/token` with env MICOLD_EDGE_NAME, MICOLD_EDGE_LINK_URL, MICOLD_EDGE_ENROLL_URL, MICOLD_EDGE_CA_SHA256, MICOLD_EDGE_UPSTREAMS; orchestrator gets `--edge-controller` and MICOLD_EDGE_NAMESPACE.

Remaining: T002 module skeletons in daemon (orchestrator/{edge_controller,edge_registry}.rs, edge/mod.rs), T007 crds/edge.yaml (generate from `micold_core::edge::crd::crd()` as YAML; core test comparing committed file), T012-T018 daemon. Design decisions found while reading code:
- Tokens already bind to a daemon id (`CreateToken.bound_daemon_id`, enroll_api.rs; `CreateRefusal::DaemonEnrolled` refuses a second one). Avoid a DB migration: an id is an edge iff an `Edge` CR of that name is known to `edge_registry` (set by the controller; set directly in tests). Deviation from research R3 (kind stored at enrollment): update R3. Minting clash check: refuse a daemon token for an id that is a known Edge and the reverse via the daemon enrolled check.
- Reuse the daemon link wholesale: edge dial = `orchestrator_link::spawn_certified(config, announcement{id=edge, caps {edge-mcp}}, None, cert)` with a DaemonConfig whose `[orchestrator]` has url/ca/cert/key. Enrollment via `enroll.rs`.
- Orchestrator: in `crates/micold-daemon/src/orchestrator/link.rs::link()` after `certify`, branch: announcement has `edge-mcp` -> require known Edge (else refuse CertificateNotEnrolled), no live link (else DuplicateName); known Edge id announcing without edge-mcp -> KindMismatch. Needs new RefuseReason variants in core announce.rs (word + message; check exhaustive matches). In `steady()` call edge_registry link_up/link_down (guard on drop). The edge shows in the daemon list too (follow-up: hide).
- Controller: `EdgeStore` trait + in-memory fake for tests; kube impl with `Api<DynamicObject>`, server-side apply status, field manager `micold-orchestrator`, lastSeen throttle 15 s; start only with `--edge-controller`.
- T017 needs a test before it (add a test task or note) and T025/T034 notes on registering in tests/edge/main.rs (tasks.md fixes). T018 e2e needs kind (likely cannot run here: say so).
- Process: tdd per-cycle evidence not kept yet (tests written beside code); reviews A/B, scoped gate, full gate, PR still to do.

## Open escalation

None.

## Follow-ups not done

None.

- Plan review: round 1 opus CHANGES (3 MAJOR), round 2 sonnet CHANGES (2 MAJOR), round 3 sonnet CLEAN; all fixed. Snapshot a64edf6a:5ce08662.
