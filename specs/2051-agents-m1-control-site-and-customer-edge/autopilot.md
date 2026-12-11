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

M1 unit 2 stopped for context (handover 2). Branch is rebased on origin/main (design PR #2360 merged, c11196feb); WIP commits local, not pushed, no PR yet. Unit 1 notes (T001, T004-T006, T008, chart T003/T007-helm/T009-T011/T018-chart/T019, facts for research R1/R2/R3) still hold: record them in research.md.

Unit 2 wrote, NOT yet compiled or tested (a `cargo check -p micold-daemon --tests` was queued behind another worktree's build lock, log /tmp/check.log may be gone; rerun `scripts/build-lock.sh cargo check -p micold-daemon --tests` detached, then fix errors):
- core: `RefuseReason::{KindMismatch, CertificateNotEnrolled, DuplicateName}` (announce.rs words kind-mismatch / certificate-not-enrolled / duplicate-name, messages, test list) and `LinkStatus` arms in core orchestrator/dial.rs. Check `cargo test -p micold-core` for schema_hash / protocol_roundtrip snapshots that may need an update.
- daemon `orchestrator/edge_registry.rs` (EdgeRegistry: set_known, is_edge, link_up -> EdgeLinkGuard with seen/closing_because/drop, refused, view, subscribe; unit tests), `orchestrator/edge_controller.rs` (EdgeApi trait over BoxFuture, `reconcile(api, registry)`, `run`, KubeEdges via kube DynamicObject + server-side apply, own rfc3339/parse_rfc3339 with tests; check rfc3339(1_781_000_000) expected string in its test is right), skeleton `orchestrator/edge_proxy.rs`, `edge/{mod,upstream}.rs` (T002 done once it compiles). `edge::main` = `micold-daemon edge` (EdgeArgs from args+env MICOLD_EDGE_NAME/LINK_URL/ENROLL_URL/CA_SHA256, ensure_enrolled via enroll::enroll, config_text, link via spawn_with + EDGE_MCP capability); wired in main.rs and lib.rs.
- `Shared.edges: Arc<EdgeRegistry>` + `edges()` accessor in orchestrator/mod.rs; `static EDGE_CONTROLLER` set by `main()` from a stripped `--edge-controller` flag; `serve_all` starts the controller (`start_in_cluster`) when set. link.rs: after certify, is_edge != announces edge-mcp -> KindMismatch (known edge without cap) or CertificateNotEnrolled (cap without Edge); AlreadyLinked on an edge -> DuplicateName (recorded on the Edge); steady() takes an EdgeLinkGuard (seen on each frame, CertificateExpired on cert expiry); certify records CertificateExpired on a CertExpired refusal.
Check: the mod.rs edit of `--edge-controller` / `EDGE_CONTROLLER` may not have applied (the first python run was denied together with a pkill; the second guarded run printed count 3 so it applied); verify with `grep -n EDGE_CONTROLLER crates/micold-daemon/src/orchestrator/mod.rs`.

Remaining: compile/fix; T002 `pub mod edge;` check; T007 `deploy/helm/micold/crds/edge.yaml` generated from `micold_core::edge::crd::crd()` (serialize to YAML; check the dev-dependency for serde_yaml, else write JSON-as-YAML) plus a core test comparing the committed file; T012 `crates/micold-daemon/tests/edge_enroll.rs` (use tests/link_cert/support.rs via `#[path]`: add helpers to set `Detached` edges, e.g. a `Detached::with_edges(&[names])` test hook; announce caps `edge-mcp`, enroll a daemon id bound by `CreateToken{bound_daemon_id}`); T013 minting clash check (unbound token can enroll any id: refuse nothing extra, the link-level KindMismatch covers it; say so in research R3: edge = an Edge CR of that name exists); T015 `tests/edge_controller.rs` with an in-memory EdgeApi fake (create -> Offline(NeverConnected); link_up -> Online; guard drop -> Offline(LinkClosed); CertificateExpired; lastSeen throttle 15 s; foreign status overwritten); T017 test of `edge::EdgeArgs` exists in edge/mod.rs (add a test task note); T018 helm micold templates already set `--edge-controller` and env; kind e2e `crates/micold-e2e/tests/edge/{main,online}.rs` + `[[test]] name = "edge"` in crates/micold-e2e/Cargo.toml (cannot run here without kind: say so); tasks.md fixes (test task before T017; tests/edge/main.rs registration notes in T025 and T034); research.md records R1 (ring-only TLS: `cargo tree -i aws-lc-rs` and `-i openssl-sys` empty), R3 (kind = Edge CR exists, no DB migration), R2 facts (kubernetes-mcp-server image `quay.io/containers/kubernetes_mcp_server` v0.2.0, grafana tag `2.7.0`); known gap to note as follow-up: the chart keeps the enrolled key in a memory emptyDir, so a re-created pod cannot re-enroll with a spent token; controller polls `list` every 5 s plus on registry change instead of a kube watch. Then tick tasks, reviews A and B, gates, PR (title ends (#2051), body ends Refs #2051).

## Open escalation

None.

## Follow-ups not done

None.

- Plan review: round 1 opus CHANGES (3 MAJOR), round 2 sonnet CHANGES (2 MAJOR), round 3 sonnet CLEAN; all fixed. Snapshot a64edf6a:5ce08662.
