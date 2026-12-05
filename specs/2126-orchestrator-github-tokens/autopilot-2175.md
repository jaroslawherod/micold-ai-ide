# Autopilot ledger — #2175 mcp-credential-relay-env-allowlist (sub-epic E of #2126)

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2175, sub-epic E of #2126 (orchestrator-owned credentials, daemon as a generic worker). 1. Credential relay for MCP tools: an agent session gets only a localhost address plus a per-session token; the orchestrator owns the real credentials (API keys, OAuth tokens) and delivers them with the work order, the same way as the `gh` shim and git credential helper; the daemon adds the real header or OAuth token on each call to the upstream MCP or HTTP server, so agents never hold those secrets. 2. Env allowlist for sessions and setup scripts: a session (and a worktree setup script) inherits only the variables named for it plus basics such as `PATH`, `HOME` and `LANG`, never the daemon's whole environment. Out of scope: the child-to-parent agent contract and stored decision gates. labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2175
- **Worktree branch**: claude/project-thread-j6nphh
- **Started**: 2026-12-05
- **Phase**: spec
- **Next step**: clarify unit: resolve the 3 [NEEDS CLARIFICATION] markers (FR-038, FR-040, FR-045) in specs/2126-orchestrator-github-tokens/spec.md

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none yet | Design (ships with the sub-epic E design PR) | not opened | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M15–M17 | sized in spec.md, tasks not yet written | | env allowlist, credential relay, e2e | | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D0 | spec | Where does E live? | Extends specs/2126-orchestrator-github-tokens/ (precedent: sub-epic D, 35f343d, PR #2141), appended text labelled Sub-epic E, no specs/2175-* dir | orchestrator override | prompt of this unit |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Review B M1 | 1 | M1 | <git rev-parse HEAD, 40 hex> | <review-snapshot.sh tree:head> | CHANGES: 2 MAJOR |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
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

## Spec unit notes

- Existing text changed: none. Appended only: Clarifications note, US12-US13, FR-037 to FR-048, SC-018 to SC-020, Out of Scope and Assumptions lines, a "Sub-epic E, current behaviour" paragraph in *Why existing tests missed it*, M15-M17 under *Milestone sizing*.
- Open markers for clarify: FR-038 (auth kinds), FR-040 (HTTP only or stdio), FR-045 (allowlist scope).
- Current behaviour found: no `env_clear` on session or setup spawns (`supervisor.rs` `apply_env_hygiene` only edits); MCP binding file from `micold_core::mcp::binding::plan` holds only the daemon's own loopback server.
- Review: review owed. No Agent tool in this cloud thread, and `claude -p --agent autopilot-reviewer` failed (not signed in). Snapshot to review: b61ddb7952d41a1e1679f30b956e0b7f0c2cde78:ab1cbaca8a27b0e8fc1e198850e769949e180853 (round 1, opus, spec rubric). Run it before the design PR.
