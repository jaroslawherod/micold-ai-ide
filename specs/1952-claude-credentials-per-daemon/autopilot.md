# Autopilot ledger — #1952 claude-credentials-per-daemon

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1952 (Claude credentials per daemon: Bedrock/Vertex/Foundry files, Claude sign-in state in web client); labels: flow:feature, effort:low
- **Kind**: feature
- **Effort**: low
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #1952
- **Worktree branch**: feat/1952_triage-claude-credentials
- **Started**: 2026-12-08
- **Phase**: milestone M1 (implemented, gate and reviews pending)
- **Next step**: M1 gate, review A/B, PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2288 | Design | merged | a31d1db58412aac948f6e0d31d0408f582bc64c5 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T010, T008a | full | Provider routes (Bedrock/Vertex/Foundry) and docs | #… | pending |
| M2 | T011–T015, T014a, T015a | full | Claude state report on daemon and wire | #… | pending |
| M3 | T016–T019, T018a | full | Claude state in the web client | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | plan | Foundry departs from path-only: daemon reads the key file at launch and sets ANTHROPIC_FOUNDRY_API_KEY on the Claude launch env only, never logged or relayed | Accepted: the issue says the daemon passes credentials to the Claude Code process | orchestrator | research.md#D1 |
| D2 | tasks | US3 (docs) folded into M1; no Polish milestone (doc-only work left to close unit); M2 backend / M3 client split of US2 avoids half-wired UI | agent-resolved | agent-resolved | tasks.md#Milestones |
| D3 | M1 | T010 (a test reading docs/user-guide) is not built: `documentation_is_not_read.rs` forbids tests reading `micold-docs` paths, since CI skips builds for doc-only changes | agent-resolved: docs checked by review B against quickstart §A | agent-resolved | crates/micold-core/tests/documentation_is_not_read.rs; .gitattributes |

## Review rounds

- plan R1 snapshot ac39581daab9ee4a0c53078c77d315f490985b99:ac9268090212710c1a20ab71a9c5553ba608edc2 CHANGES; R2 snapshot 2f7e3dddff30b99a92ef3672c588f49699758b3e:ac9268090212710c1a20ab71a9c5553ba608edc2 CLEAN

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | b7a7f81b6677452b108c125e0d2a6a1a48823227 | 1431f67753d48c1ea7632af18bde2428e371682f:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR, fixed |
| Spec | 2 | fix diff | b7a7f81b6677452b108c125e0d2a6a1a48823227 | same | CLEAN (2 MINOR fixed, prose only) |
| plan | 2 | diff | c36d8e74a554aebe28dd9cef4c88ab6f27042986 | 2f7e3dddff30b99a92ef3672c588f49699758b3e:ac9268090212710c1a20ab71a9c5553ba608edc2 | CLEAN |
| tasks | 2 | design | a9990d993de968599d4180b589e06ff4294de859 | 0ecd89b2197ecd5bef8456ab1bc08e811e41331c:5c7cfe5137c21d903bd129b533f9a6153575b684 | MINOR-ONLY (R1 2 MAJOR fixed; R2 1 MAJOR+2 MINOR fixed, author-checked) |
| tasks | 2 | design | 802dad8e116640ca46ad6ea6a00a3c29c6bcbec9 | 8c41f9d071d1b8c22c4a5161d198c89f7c118ddd:802dad8e116640ca46ad6ea6a00a3c29c6bcbec9 | MINOR-ONLY (rebased onto main, spec files checked against #2277 changes: no conflict) |

## Declined review findings

Tasks R1 (opus): 2 MAJOR + 3 MINOR all fixed (test-first split tasks, T011 scope, file paths); round 2 (sonnet): 1 MAJOR (T018 split) + 2 MINOR fixed, checked by author, no round 3.

None (plan round 1: 3 MAJOR + 2 MINOR all fixed; round 2 CLEAN; one optional MINOR left).

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 implemented, UNCOMMITTED in the worktree (T001-T010 ticked; T010 not built, D3). Done: core
(ClaudeProvider, V20, P1 file check, provider_env, resolved view), daemon (state.rs provider env +
start refusal, tests/claude_provider_env.rs wired in Cargo.toml, config_check test), docs section,
contract probe. core `daemon_config` tests green (158). Review A round 1 (opus): F1 MAJOR fixed
(with_configured_env sets route vars even if file unreadable; respawn), F2 fixed (allowlist refuses
reserved names), F4 fixed (error text `key: path: state`), F3 MINOR declined (no extra test).
Review B (sonnet, agent ae9f08c37db6b4c94) was dispatched on the pre-fix tree; its report may be
lost: re-dispatch review B. NEXT: add a core test for the F2 allowlist refusal and run
`cargo fmt`; run scoped gate (earlier run g1.log was on the pre-fix tree), fix failures
(daemon crate tests incl. claude_provider_env, config_check not yet run); review B; record
verdicts (review-snapshot.sh, record-verdict.sh); full gate (`mise run gate`); commit; PR titled
`feat(1952): Claude provider routes for Bedrock, Vertex and Foundry (#1952)`. Review B round 1 (sonnet, arrived late, on the pre-fix tree): F1 MAJOR add tests to
claude_provider_env.rs: Foundry key absent from captured tracing output and errors, a non-Claude
launch lacks the provider vars, an unreadable-file case; F2 MAJOR Verify not run (build lock),
run it; F3 MAJOR plan drift: write specs/1952-claude-credentials-per-daemon/drift-M1.md for
files.rs (P1 check), ai_cli_seed.rs, provision/ai_cli.rs (struct fields), daemon Cargo.toml
([[test]] wiring; the test sets PATH so it is its own target, not tests/main.rs), and drop
claude_provider_docs.rs (D3); F5 MINOR quote the full Usage Policy sentence. Build lock is
often held by other worktrees: run detached and hold.sh. None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None. <or, one question:>

```
- **Category**: <number and name from rules/escalation.md>
- **Question**: <one sentence>
- **Options**:
  1. <label> (Recommended) — <description>
  2. <label> — <description>
- **Recommended**: <label> — <reason>
- **Evidence**: <paths, commands, results>
- **Banner**: sent <date>
```

<A batch: `### Q1`, `### Q2`... each holding Question, Options, Recommended and Evidence; Category and
Banner stay above them. `scripts/autopilot/run-status.sh` reads these fields.>

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
- Plan finding: Foundry has no key-path variable, so the daemon reads the file for Foundry only (spec amended; research D1).
