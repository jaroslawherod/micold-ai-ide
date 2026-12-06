# Autopilot ledger — #2175 mcp-credential-relay-env-allowlist (sub-epic E of #2126)

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2175, sub-epic E of #2126 (orchestrator-owned credentials, daemon as a generic worker). 1. Credential relay for MCP tools: an agent session gets only a localhost address plus a per-session token; the orchestrator owns the real credentials (API keys, OAuth tokens) and delivers them with the work order, the same way as the `gh` shim and git credential helper; the daemon adds the real header or OAuth token on each call to the upstream MCP or HTTP server, so agents never hold those secrets. 2. Env allowlist for sessions and setup scripts: a session (and a worktree setup script) inherits only the variables named for it plus basics such as `PATH`, `HOME` and `LANG`, never the daemon's whole environment. Out of scope: the child-to-parent agent contract and stored decision gates. labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2175
- **Worktree branch**: claude/project-thread-ys1w0i
- **Started**: 2026-12-05
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2176 | Design (sub-epic E spec, plan, tasks) | merged | 82f2c73 |
| #2185 | M15 session env allowlist | merged 2026-12-06 | 3c57cab |
| #2195 | M16 credential relay | merged 2026-12-06 | 95685c8 |
| #2202 | M17 kind e2e of relay and allowlist | merged 2026-12-06 | dea1998 |
| CLOSE_PR | Close (#2175 sub-epic E) | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M15 | T101–T109, T104a, T107a | full | explicit session environment and allowlist (needs #2126 M4, M5a) | #2185 | merged (3c57cab) |
| M16 | T110–T119, T112a, T115a, T116a | full | credential relay (needs M5a, M5b); 10 tasks, kept whole: the relay, store and hand-over share one acceptance path (US12) | #2195 | merged (95685c8) |
| M17 | T120–T122 | full | e2e on kind with fakes | #2202 | merged (dea1998) |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| Q1 | clarify | FR-038 auth kinds first | static header or API key; OAuth refresh later | jaro 2026-12-05 | decision card |
| Q2 | clarify | FR-040 stdio vs HTTP | HTTP and streamable HTTP only | jaro 2026-12-05 | decision card |
| Q3 | clarify | FR-045 allowlist scope | per project, daemon-wide default | jaro 2026-12-05 | decision card |
| D0 | spec | Where does E live? | Extends specs/2126-orchestrator-github-tokens/ (precedent: sub-epic D, 35f343d, PR #2141), appended text labelled Sub-epic E, no specs/2175-* dir | orchestrator override | prompt of this unit |
| D1 | spec | FR-046 upgrade behaviour for an install with no allowlist? | Basics plus daemon-set variables only, plus a one-time notice listing dropped variable names (never values) | recommended default, per orchestrator | review round 1 F2 |

## CI rounds (PR #2202)

- Round 1 (41577fddf): kind job red only in `relay::a_real_session...`: the second session's env never held SECRET_PROBE. Root cause: the AI-CLI spawn path in `start_session_gated` added `task_env_for` but not the allowlisted variables (a shell, setup script and `ai_cli_env_for` use `passed_env_for`), so a real CLI never received an allowlisted name (FR-044, SC-020). Fix: use `passed_env_for` there. The timeout now prints a survey of the daemon container's processes (pid, parent, state, command line, env names).

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review (sub-epic E) | 1 | E spec | 57bc168 | b61ddb7952d41a1e1679f30b956e0b7f0c2cde78:ab1cbaca8a27b0e8fc1e198850e769949e180853 | CHANGES: 5 MAJOR (F1-F5), 3 MINOR (F6-F8); all fixed in the next commit, round 2 owed (orchestrator runs it) |
| Spec review (sub-epic E) | 2 | round-1 fixes | 7934fa1 | scoped diff 57bc168..7934fa1 (sonnet) | CHANGES: 1 MAJOR (reserved list missed GIT_CONFIG_*, GIT_SSH_COMMAND, GH_HOST); fixed by orchestrator: FR-045 reuses daemon_config `is_reserved` plus GH_TOKEN, GITHUB_TOKEN, GIT_ASKPASS, GIT_TERMINAL_PROMPT. Spec accepted. |
| Plan review (sub-epic E) | 1 | E plan | d65f2ac | bdedaa276ec5737f3260bc62bd82dda8819bcfd4:4e293fb62ea31e7fded8bf41b905f3d23c9817d0 | CHANGES: 5 MAJOR (F1-F5), 3 MINOR (F6-F8); all fixed in the next commit, round 2 owed (orchestrator runs it) |
| Plan review (sub-epic E) | 2 | round-1 fixes | 687b8f4 | scoped d65f2ac..687b8f4 (sonnet) | CLEAN with 2 MINOR; both applied in plan.md: D19 idle timeout mechanism (channel-receive timeout, ureq `http_status_as_error(false)`; ureq source not in the registry here, implementer verifies option names), full path of `OrchestratorGithubTokens.tsx` |
| M17 review A (code-review, opus) | 1 | M17 diff | 182b65927 | c388b940eeeaa80298cb29f43db65758d42b99d7:182b65927e3db3f4a28ea075e3f41a22001411b4 | CHANGES: A-F1 MAJOR fixed (tokenless location order no longer points git at a task socket; unit test red then green); A-F2 MAJOR declined (refusal is the design, FR-043); A-F3 MAJOR fixed (refusals counted after they settle); A-F4 MAJOR fixed (rows counted by JSON-RPC id of the test's own calls); A-F5 fixed (capability checked before the token is handed over, hand-over noted after the order is sent; test red then green); A-F6, F7, F8 fixed. Round 2 owed (orchestrator, sonnet, prompt /tmp/scratch-2175/review-a-r2-prompt.txt; fix head f75ce103a, snapshot 83119a872d348ec8e493b3f5ec8c4cadd2e939c2:f75ce103a9eb7de6ee5e8bd6e7f3b882f2812281) |
| M17 review B (conformance, sonnet) | 1 | M17 diff | 182b65927 | c388b940eeeaa80298cb29f43db65758d42b99d7:182b65927e3db3f4a28ea075e3f41a22001411b4 | CHANGES: B-F1 MAJOR fixed (process scan while session 1 lives); B-F2 MAJOR fixed by reading SC-019 as stale-vs-new task, recorded in drift-M17.md (a second live task needs a second worktree); B-F3 MAJOR fixed (PATH, HOME, TERM, LANG asserted in session and setup output); B-F4, F5, F6 fixed. Round 2 owed (sonnet, prompt /tmp/scratch-2175/review-b-r2-prompt.txt) |
| M17 review A (code-review, sonnet) | 2 | fix diff 182b65927..f75ce103a | f75ce103a | 83119a872d348ec8e493b3f5ec8c4cadd2e939c2:f75ce103a9eb7de6ee5e8bd6e7f3b882f2812281 | CLEAN. One MINOR left for later: the worktree-order path (directory.rs ~886) still hands over the token before require_relay can refuse; same ordering A-F5 fixed for location orders |
| M17 review B (conformance, sonnet) | 2 | fix diff 182b65927..f75ce103a | f75ce103a | 83119a872d348ec8e493b3f5ec8c4cadd2e939c2:f75ce103a9eb7de6ee5e8bd6e7f3b882f2812281 | CLEAN; SC-018, SC-019 (stale-vs-new reading), SC-020 proven by reading; kind run is CI |
| Tasks review (sub-epic E) | 1 | T101–T122, M15–M17 | 687b8f4 + uncommitted tasks.md/plan.md | 3b18a0fd2d8975c2d7742dbaf4104b64fc5956dd:687b8f42c4d92a56a2a66f35a05e9c9b8ad9a8ca | CHANGES: 2 MAJOR (F1, F2), 3 MINOR (F3-F5); all fixed in the next commit, round 2 owed (orchestrator runs it, sonnet) |
| Tasks review (sub-epic E) | 2 | round-1 fixes | c163584 | scoped diff 5115382..c163584 (sonnet) | CLEAN |
| M15 review A (code-review, opus) | 1 | M15 diff, PR #2185 (code at 3b34888) | 0791789 | 9d4cd7225796c92e04dc818081368c0ae58f8390:07917897511976e621b850e717d2b263d6d347b4 | CHANGES: A-F1 MAJOR (notice lost on orchestrator restart) fixed: stored in the registry DB (migration 0007) before the ack, dismissed by `dismiss_env_notice`, test through a restart seen red then green; A-F2 MAJOR declined (Linux only); A-F3 fixed (respawn records, removals drop `env_received`); A-F4 fixed; A-F5 fixed (warning naming the project). Round 2 owed (orchestrator, sonnet, on the fix diff) |
| M15 review B (conformance, sonnet) | 1 | M15 diff | 0791789 | 9d4cd7225796c92e04dc818081368c0ae58f8390:07917897511976e621b850e717d2b263d6d347b4 | CHANGES: B-F1 MAJOR fixed (daemon-wide default shown and edited in the client, `get/set_daemon_env_allowlist`, daemon writes `session.env_allowlist`, en/pl, jest; cut removed from drift-M15.md); B-F2 fixed (cycle-log M15 section, honest about code-with-tests); B-F3 fixed (path-by-path list in drift-M15.md; `scripts/api-types.sh` was run, generated files not hand-edited); B-F4 fixed (notice kept durably, local-mode note and client test); B-F5 setup test added, structured spawn test not feasible (needs a provider CLI); B-F6 Playwright not runnable here, CI runs it. Round 2 owed |
| M15 review A (code-review, sonnet) | 2 | M15 | d4e1507a9bb129d632f7831489b860f47fa03a12 | 70746ecd49d971cb6e396f84907a4817a6c585ea:d4e1507a9bb129d632f7831489b860f47fa03a12 | CLEAN: round-1 fixes hold |
| M15 review B (conformance, sonnet) | 2 | M15 | d4e1507a9bb129d632f7831489b860f47fa03a12 | 70746ecd49d971cb6e396f84907a4817a6c585ea:d4e1507a9bb129d632f7831489b860f47fa03a12 | CLEAN: Verify green, plan-drift no MISSING |
| M15 review B (conformance, sonnet) | 3 | M15 | 0941550df18f9c5957a6b8c4421d046a0d7018e2 | diff 9205d789a..0941550df | CLEAN: e2e locator fix for CI red (alert is section-level), 1 MINOR |

Round 1 fixes: F1 five Sub-epic E edge-case bullets (empty, failure, concurrency, browsers, daemon restart with sweep and token refusal). F2 FR-046 decided (D1), US13-5 points at FR-046 with expected environment. F3 FR-045/US13-4 name GH_TOKEN, GITHUB_TOKEN, GIT_ASKPASS and every MICOLD_* name (covers MICOLD_TOKEN_PATH, MICOLD_ORCHESTRATOR_SOCKET) and the message text. F4 FR-040 limited to daemon-written config; user-configured servers moved to Out of Scope. F5 checklist lines added (marker line left unticked until clarify). F6 work order carries names only. F7 Out of Scope: relay requires an orchestrator. F8 three Key Entities.

Tasks round 1 fixes: F1 red task T104a before T105. F2 red tasks T112a (capability pair, update/revoke, audit) and T115a (plan_relay, RelayUnavailable, lease and sweep); T114 gains upstream 401 and 502 naming the credential. F3 Dependencies line and M15/M16/M17 headers agree. F4 client red tasks T107a, T116a (paths follow apps/client/tests/settings, tests/i18n/catalog.test.ts, e2e/*.spec.ts); T118 moved before T114. F5 crate paths on T112-T118, T120/T121 tagged US12+US13, T108 uses the generated validator.

Plan round 1 fixes: F1 relay-owned header-aware parser, forwarded-header allowlist, Mcp-Session-Id test (plan D19, work-order.md). F2 request-body cap and 411/413, streaming close-delimited writer, bounded channel bridge, connect and idle timeouts, per-task stream cap, tests (a) to (h). F3 bind failure is a skipped entry with `SkipReason::RelayUnavailable`; `upstream_unsupported` only for the capability gap. F4 sub-epic E test rows per layer (jest, Playwright, i18n, geometry) and quickstart E steps 7-8 (visual pass). F5 Sub-epic E Constitution re-check over all eight principles, doc pages, migration note, shared primitives (paths verified to exist). F6 `list_session_env` dropped (`env_received`). F7 port moved to listener state, `pub(crate)` plus re-export, only GIT_ASKPASS and GIT_TERMINAL_PROMPT new. F8 EnvNotice resend until `EnvNoticeAck`, best-effort wording, `HeldTokens.kind` serde default github.

## Declined review findings

| Milestone | Review | Finding | Why declined |
| M17 | A round 1 | A-F2 MAJOR: a daemon without `mcp-relay/1` refuses `create_session` for a project with upstreams mapped (rolling upgrade) | Refusal with `upstream_unsupported` is the specified behaviour (plan, FR-043: the client shows it), kept equal to the worktree order's; starting a session without the credentials it was mapped would be the silent degradation the plan forbids. Recorded in drift-M17.md. |
| M15 | A round 1 | A-F2 MAJOR: case-insensitive `PATH` on Windows | Micold is Linux only (jaro, #1897); no Windows handling is added. The Windows basics the first user-guide text listed were removed (prose fix, `daemon-configuration.md`). |
|---|---|---|---|

## Handover

M17 merged as #2202 (dea1998). Reviews A/B CLEAN after round 2; kind CI took 3 rounds (first lacked the #2191 image; second caught a real bug: AI CLI sessions skipped allowlisted env, fixed in state.rs `start_session_gated`; third was a main merge). Deferred M16 items stay deferred (drift-M16.md). Next: the close unit, in a fresh thread.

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

- Deferred from M16, each needs a protocol change (see drift-M16.md): an audit row per credential use (`upstream.used`); a typed kind for held tokens (`HeldTokens.kind`); a session notice when the relay is unavailable (`SkipReason::RelayUnavailable`).
- Close (#2175): worktree-order ordering fixed (`require_relay` before the token is built); covered by the daemon-level test `ws_upstreams::a_refused_worktree_order_hands_over_no_token_first`, not by kind e2e (kind daemons all announce `mcp-relay/1`). Test-strength E-3, E-4, E-5 of `tdd/verification-E.md` fixed.
- Still open from `tdd/verification-E.md`: E-2 (HIGH) no spawn-level test that a structured session starts from `apply_session_base` (needs a fake provider CLI at `structured.rs`); E-6 to E-12 (MED/LOW: stand-in filter in `startup_script.rs`, eager tests, fixed sleeps, close assertions). The verdict was FAIL on test-after discipline for M15/M16 (no reds recorded, squash merges hide order); accepted, not rewritable after the fact.
- Close gate (this container): fmt and clippy green; `scripts/gate.sh` stops at the missing `cargo nextest`, so `cargo test --workspace --no-fail-fast` ran: only the known container failures (root-permission tests, `a_signed_commit_succeeds_with_the_delivered_key`) plus two load flakes that pass alone (`mcp_relay::a_stateful_upstream_gets_its_session_id_back_and_the_reply_is_unchanged` 502, `link_drop`); `scripts/tests/autopilot.test.sh`, `container-runtime.test.sh`, `local-stack-kind.test.sh` fail here (container PATH/tools), untouched by this diff. CI runs the full gate.
- The spec's `**Status**` stays `Draft`: spec.md covers all of #2126, only sub-epic E is closed here.
- Close-unit limits: no `Agent` tool was available, so no fresh-subagent diff review ran; the diff is one 2-line fix and tests, each mutation-checked. `speckit-converge` skipped: review B CLEAN for M15 and M17, M16 checked by plan-drift (recorded in drift-M16.md).

- M15 scope cut, recorded in `drift-M15.md` (the daemon-wide default allowlist cut was removed by review B-F1: it is now shown and edited in the client): the upgrade notice is a `DaemonMsg::EnvNotice` shown on the daemon's Settings row, not an `attention.rs` item; a work order refusal is an `OperationError` `env_reserved:`, not a `WorkOrderAck`.
- M15 Playwright spec `apps/client/e2e/settings-allowlist.spec.ts` was written but not run here (no browsers in the container); CI runs it.
- Round-1 fixes gate (this container): fmt, clippy `-D warnings` over the workspace, `cargo test --workspace --no-fail-fast` (nextest missing) then the touched targets again, client jest (123 suites), eslint and `scripts/api-types.sh --check` all green except the container-only failures below; `scripts/tests/container-runtime.test.sh` and `local-stack-kind.test.sh` fail here on missing tools in the sandboxed PATH (`rm: command not found`), untouched by this diff; CI runs the rest.
- Gate in this container: `cargo nextest` is missing, so `cargo test --workspace` ran; 4 root-permission tests and `a_signed_commit_succeeds_with_the_delivered_key` (no `ssh-keygen`) fail only here.

## Spec unit notes

- Existing text changed: none. Appended only: Clarifications note, US12-US13, FR-037 to FR-048, SC-018 to SC-020, Out of Scope and Assumptions lines, a "Sub-epic E, current behaviour" paragraph in *Why existing tests missed it*, M15-M17 under *Milestone sizing*.
- Open markers for clarify: FR-038 (auth kinds), FR-040 (HTTP only or stdio), FR-045 (allowlist scope).
- Current behaviour found: no `env_clear` on session or setup spawns (`supervisor.rs` `apply_env_hygiene` only edits); MCP binding file from `micold_core::mcp::binding::plan` holds only the daemon's own loopback server.
- Review: review owed. No Agent tool in this cloud thread, and `claude -p --agent autopilot-reviewer` failed (not signed in). Snapshot to review: b61ddb7952d41a1e1679f30b956e0b7f0c2cde78:ab1cbaca8a27b0e8fc1e198850e769949e180853 (round 1, opus, spec rubric). Run it before the design PR.
- Plan unit: appended Sub-epic E to plan.md (design, D19 to D24, requirement-map rows, M15-M17 rows, complexity), research.md (D19-D24), data-model.md, contracts/work-order.md, contracts/client-api.md, quickstart.md section E. Nothing rewritten, no new feature dir, no new crate (hyper/reqwest not in tree; ureq reused).
- PROVISIONAL answers planned on (clarify pending with the user; spec markers left): FR-038 static header/API key first, OAuth refresh later; FR-040 HTTP and streamable-HTTP only, stdio out; FR-045 per-project allowlist in registry plus daemon-wide default (union). Each is a seam in the plan (auth enum, one relay module, work-order field).
- Plan additions beyond the spec to check in review: capability `session-env/1`; `DaemonMsg::EnvNotice`; `env_received` in SessionSummary; error codes `env_reserved`, `upstream_unsupported`.
- Plan review round 1 owed (orchestrator runs it; no Agent tool here). Snapshot: bdedaa276ec5737f3260bc62bd82dda8819bcfd4:4e293fb62ea31e7fded8bf41b905f3d23c9817d0 (opus, plan rubric).
- Tasks unit: appended Sub-epic E phase (T101–T122) and M15–M17 to tasks.md, Dependencies line updated; no other milestone touched. `tdd/` holds only `cycle-log.md` (no test-list.md), so no test-list entries were added; red-test tasks lead each milestone instead. Provisional clarify answers are seams, noted at the head of the phase. M16 has 10 tasks and stays whole (one acceptance path). Tasks review round 1 owed (orchestrator runs it, opus, tasks rubric); `speckit-analyze`, checklist closing, gate and PR are also owed to the orchestrator (no Agent tool here).

- M16 review B round 1 fixes (part 3): added ws test a_task_holding_a_credential_sees_its_replacement_and_removal (UpstreamUpdate/Revoke via a blocking post-checkout hook; `UpstreamHoldings::value_of` accessor), asserted the `upstream.handed` audit row, recorded the M16 deferrals in spec FR-043, tasks T112a/T113/T115a and drift-M16.md. Finding 6 ignored (merge noise).
