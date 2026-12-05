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
- **Phase**: plan
- **Next step**: orchestrator runs plan review round 2 (sonnet, scoped to the round-1 fix diff), then tasks unit. Clarify still pending with the user.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none yet | Design (ships with the sub-epic E design PR) | not opened | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M15 | tasks not yet written | full | env allowlist (needs #2126 M4, M5a) | | planned |
| M16 | tasks not yet written | full | credential relay (needs M5a, M5b) | | planned |
| M17 | tasks not yet written | full | e2e on kind with fakes | | planned |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D0 | spec | Where does E live? | Extends specs/2126-orchestrator-github-tokens/ (precedent: sub-epic D, 35f343d, PR #2141), appended text labelled Sub-epic E, no specs/2175-* dir | orchestrator override | prompt of this unit |
| D1 | spec | FR-046 upgrade behaviour for an install with no allowlist? | Basics plus daemon-set variables only, plus a one-time notice listing dropped variable names (never values) | recommended default, per orchestrator | review round 1 F2 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review (sub-epic E) | 1 | E spec | 57bc168 | b61ddb7952d41a1e1679f30b956e0b7f0c2cde78:ab1cbaca8a27b0e8fc1e198850e769949e180853 | CHANGES: 5 MAJOR (F1-F5), 3 MINOR (F6-F8); all fixed in the next commit, round 2 owed (orchestrator runs it) |
| Spec review (sub-epic E) | 2 | round-1 fixes | 7934fa1 | scoped diff 57bc168..7934fa1 (sonnet) | CHANGES: 1 MAJOR (reserved list missed GIT_CONFIG_*, GIT_SSH_COMMAND, GH_HOST); fixed by orchestrator: FR-045 reuses daemon_config `is_reserved` plus GH_TOKEN, GITHUB_TOKEN, GIT_ASKPASS, GIT_TERMINAL_PROMPT. Spec accepted. |
| Plan review (sub-epic E) | 1 | E plan | d65f2ac | bdedaa276ec5737f3260bc62bd82dda8819bcfd4:4e293fb62ea31e7fded8bf41b905f3d23c9817d0 | CHANGES: 5 MAJOR (F1-F5), 3 MINOR (F6-F8); all fixed in the next commit, round 2 owed (orchestrator runs it) |

Round 1 fixes: F1 five Sub-epic E edge-case bullets (empty, failure, concurrency, browsers, daemon restart with sweep and token refusal). F2 FR-046 decided (D1), US13-5 points at FR-046 with expected environment. F3 FR-045/US13-4 name GH_TOKEN, GITHUB_TOKEN, GIT_ASKPASS and every MICOLD_* name (covers MICOLD_TOKEN_PATH, MICOLD_ORCHESTRATOR_SOCKET) and the message text. F4 FR-040 limited to daemon-written config; user-configured servers moved to Out of Scope. F5 checklist lines added (marker line left unticked until clarify). F6 work order carries names only. F7 Out of Scope: relay requires an orchestrator. F8 three Key Entities.

Plan round 1 fixes: F1 relay-owned header-aware parser, forwarded-header allowlist, Mcp-Session-Id test (plan D19, work-order.md). F2 request-body cap and 411/413, streaming close-delimited writer, bounded channel bridge, connect and idle timeouts, per-task stream cap, tests (a) to (h). F3 bind failure is a skipped entry with `SkipReason::RelayUnavailable`; `upstream_unsupported` only for the capability gap. F4 sub-epic E test rows per layer (jest, Playwright, i18n, geometry) and quickstart E steps 7-8 (visual pass). F5 Sub-epic E Constitution re-check over all eight principles, doc pages, migration note, shared primitives (paths verified to exist). F6 `list_session_env` dropped (`env_received`). F7 port moved to listener state, `pub(crate)` plus re-export, only GIT_ASKPASS and GIT_TERMINAL_PROMPT new. F8 EnvNotice resend until `EnvNoticeAck`, best-effort wording, `HeldTokens.kind` serde default github.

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
- Plan unit: appended Sub-epic E to plan.md (design, D19 to D24, requirement-map rows, M15-M17 rows, complexity), research.md (D19-D24), data-model.md, contracts/work-order.md, contracts/client-api.md, quickstart.md section E. Nothing rewritten, no new feature dir, no new crate (hyper/reqwest not in tree; ureq reused).
- PROVISIONAL answers planned on (clarify pending with the user; spec markers left): FR-038 static header/API key first, OAuth refresh later; FR-040 HTTP and streamable-HTTP only, stdio out; FR-045 per-project allowlist in registry plus daemon-wide default (union). Each is a seam in the plan (auth enum, one relay module, work-order field).
- Plan additions beyond the spec to check in review: capability `session-env/1`; `DaemonMsg::EnvNotice`; `env_received` in SessionSummary; error codes `env_reserved`, `upstream_unsupported`.
- Plan review round 1 owed (orchestrator runs it; no Agent tool here). Snapshot: bdedaa276ec5737f3260bc62bd82dda8819bcfd4:4e293fb62ea31e7fded8bf41b905f3d23c9817d0 (opus, plan rubric).
