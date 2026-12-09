# Autopilot ledger — #2277 settings-refine

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "refine settings. Add more per project settings like default prompt, mcp servers tokens . Right now it looks like it's a bit out of sync there are projects that I've removed but there is no project that I've added recently. Make it more usefull - improve user experience on how to see when sections starts when ends use material cards, make settings full screen" labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2277
- **Worktree branch**: claude/project-thread-9e4ba1
- **Started**: 2026-12-08
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2278 | Design | merged | b7a7f81b6 |
| #2281 | M1 | merged | e7db61f77 |
| #2301 | M2 | merged | 18513a8c6 |
| #2302 | M3 | merged | b705fe6d5 |
| #2305 | M4 | merged | 927da14d4 |
| close | Close | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T020 | full | Registry follows the sidebar | #2281 | merged e7db61f77 |
| M2 | T021–T029 | full | Full-screen cards and project card | #2301 | merged 18513a8c6 |
| M3 | T030–T037a | full | Default prompt per project | #2302 | merged |
| M4 | T038–T043 | full | MCP servers and tokens per project (last) | #2305 | merged 927da14d4 |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | Delete MCP tokens with a forgotten project's entry? | Yes, after a confirmation naming them | jaro (card, 2026-12-08) | spec.md#Clarifications |
| D2 | clarify | Per-project default prompt replaces or appends? | Replaces the daemon-wide default | provisional recommended, pending jaro | spec.md#Clarifications |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review | 1 | spec.md | (uncommitted at review) | 0cc36daead0ff96f92192905604b47664598a884:9d36b2f19521568490ff5ff283c4c9bfea48da0d | CHANGES (run in orchestrator): F1 MAJOR browser-differences edge case, fixed; F2 MINOR SC-004 checkable, fixed; F3 MINOR story 5 last milestone, fixed. Prose-only fixes except F1 (adds test-scope claim): orchestrator runs round 2 |
| Spec review | 2 | spec.md | 66b105428 | 996c3711822a89cf7602c8d8ca7b2733c0ab28de:66b1054288a8eaadda665577865c454a4ca7428d | CLEAN (orchestrator, sonnet) |
| Plan review | 1 | plan.md, research.md, data-model.md, contracts/client-api.md, quickstart.md | 57b31d7e5 | f9472b305149050dd97a8b6d5b71d6ce8a800a38:57b31d7e591b8e52c136d66f9901bf71cb0edfc7 | CHANGES (opus, orchestrator): F1 HIGH no pruning of empty unplaced rows, fixed (prune_empty_unplaced); F2 HIGH stale placement on stateless daemon, fixed (R2 deviation, commit before ack); F3 MEDIUM reconcile/relist race, fixed (mode from `restarted`, one task); F4 MEDIUM prefill lookup, fixed (contract); F5 LOW MCP name scope, fixed; F6 LOW kind restart case, fixed. Fixes add behaviour claims: round 2 (sonnet) by orchestrator |
| Plan review | 2 | plan, research | 583d34f44 | 5ea841cf7618c5843c221ecf41a81594d98d4ff5:583d34f44b7b0e6ef561f85c55bc45253e16ed62 | CLEAN (sonnet, orchestrator); MINOR fixed: R2 stale placement is cleared by forgetting again, not placed-nowhere/delete |
| Tasks review | 1 | tasks.md | 0bce889a4 | 1b934881…:0bce889a… | CHANGES (opus, orchestrator): F1 MAJOR ledger table order, fixed; F2 MAJOR clone uncovered (FR-001, SC-002), fixed (T004, T009, T011, T014); F3 MAJOR FR-011 focus order untested, fixed (T021); F4 MINOR M3 closing task, fixed (T037a). Round 2 (sonnet) by orchestrator |
| Tasks review | 2 | tasks.md | (uncommitted at review) | f6e766fdd74f2af880a1c8b4743a9cb5c131a605:0bce889a4518b30d196296abd1903f588ae3ec54 | CLEAN (sonnet, orchestrator, at head b3489e159) |

| Code review M1 | 1 | M1 diff (T001–T020) | (uncommitted at review) | inline | CLEAN (inline by the M1 unit: no Agent tool in this cloud unit; orchestrator should run a fresh-context review B before merge) |
| Code review B M1 | 1 | PR #2281 diff | (orchestrator) | — | CHANGES (orchestrator): M1 failed poll hid list, fixed (keep last list, inline error); M2 stale delete confirmation after refusal, fixed (close + reload on failure, `useRequest.run` onFail); M3 reconcile list/drop in separate transactions, fixed (one write transaction, placements read inside it; guard test `a_full_reconcile_keeps_placements_added_beside_it` passed before the fix too, the race is not deterministic in-process); LOW fake timers, remount test, Set dedupe, fixed. Re-review by orchestrator |
| Code review A M2 | 1 | M2 diff f2fc7f2 | f2fc7f2 | inline (code-review high, forked) | CHANGES: 5 important + 3 nits, all fixed in 605254b: stale section tops (tops now from card heights, follow a pick while sections load), Projects blank on token load failure, collapse unmounted edits (now hidden), out-of-order group saves (numbered, older dropped; reload before a save dropped), last section not marked at end; nits: stale delete confirmation (keyed), reduced-motion rescroll (ref), heading levels (groups h4) |
| Code review B M2 | 1 | PR #2301 diff | (orchestrator) | — | CHANGES: F1 drift unrecorded, fixed (`drift-M2.md`, one reason per path; plan-drift.sh not changed, outside this flow's ownership); F2 T024 i18n/contrast assertions missing, fixed (`catalog.test.ts` and `pseudo.test.ts` cover the new keys, new `tests/theme/contrast.test.ts` checks the card/index token pairs at 4.5:1 light and dark); F3 no TDD cycle log: this feature does not run the speckit-tdd loop (no `tdd/` dir, plan names none), red evidence is the T021-T024 test-first tasks; nothing recorded. Re-review by orchestrator |

## M2 notes

- Previous PR #2281 merged at e7db61f77 (passed by the orchestrator). `branch-start.sh 2281` printed `PREVIOUS-PR-OPEN: #2281 is UNKNOWN` (gh GraphQL unauthenticated); the branch already held main e7db61f + the ledger handover, so it was used as is.
- Layout: Settings route has no `AppShell`; it keeps `?`, Ctrl+K and Alt+N itself. Sections: account, appearance, **projects** (new, the registry moved out of Tokens), daemons, integrations, tokens. Index entries are links with `aria-current="location"` (axe refused `aria-selected` on a link).
- Superseded tests (FR-008 replaces #2232 FR-005 and the 2174 narrow list level): removed `e2e/settings-drawer.spec.ts`, `tests/shell/SettingsDrawer*.test.tsx`, the two narrow-list cases of `settings.spec.ts`, the two drawer cases of `settings-shortcuts.spec.ts`, and the Settings case of `topbar.spec.ts` (BUG-2231 home link; Settings has no top app bar now). New: `tests/shell/SettingsRoute.test.tsx`.
- `ProjectSettingsEditor` gained `part` (repository | jira): the two groups save separately; their saves no longer reset the other part's edits.
- Local runs: jest 1486 passed with coverage, diff coverage 95.6%; Playwright chromium (installed Chrome) 210 passed; firefox and webkit not installed here, CI runs them. Visual pass (light, dark, 360, 1440, chromium) looked right.
- Local gate: no Rust changed; the full cargo gate is left to CI.

## M4 notes

- Previous PR #2302 merged at b705fe6d5 (passed by the orchestrator). The branch already held main b705fe6 plus the handover; `branch-start.sh` not run (gh porcelain refused in the cloud), used as is.
- Server side was already there: #2175 upstream credentials + `project_upstreams`, and M1's `delete_project` with `remove_credentials` (D1) and the card's delete confirmation naming them. M4 is the `ProjectMcpGroup` card group, strings, user guide and tests; mock parity needed nothing new.
- `ProjectMcpGroup`: add = `add_upstream_credential` (header `Authorization`, scheme `Bearer`) then `map_project_upstreams` built from a fresh list read (a refused map removes the credential again); pick = map; replace = `replace_upstream_credential` (says when the server is shared with other projects); remove = unmap, then `remove_upstream_credential` when no project uses it. The orchestrator-wide `upstream_name_taken` shows as "taken by another MCP server of the orchestrator; names are unique orchestrator-wide".
- T038: new `ws_project_delete::a_project_s_mcp_servers_go_with_its_entry_and_leave_no_value_behind` (map, name-taken and invalid-URL refusals store nothing, value file gone with the entry, no file holds the marker). `grants_for`, replace/remove deleting the value file and non-owner refusal were already covered by #2175's `ws_upstreams` tests, not repeated. Tests were written beside the code, not strictly red first.
- T039: kind `tokens::project_mcp` compiles (`cargo check -p micold-e2e --tests`); not run here (no cluster). It reads the audit through the `MICOLD_AUTH_TEST_CONTROL` hook (`/audit`) that `ci/tokens.yaml` enables.
- T040/T043: jest `projectMcp.test.tsx` 6 passed; Playwright `settings-mcp.spec.ts` 3 passed in chromium (installed Chrome); firefox and webkit left to CI.
- Review A (code-review high, forked): 3 important fixed (mapping from a stale/unloaded list, add/pick disabled until loaded, remove applies the unmap before the delete), nits fixed: shared-server note on replace, guide wording on when a change applies, e2e cleanup before add, bounded `goBack`. Declined: extracting a shared row with `OrchestratorUpstreams.tsx` (labels and actions differ; duplication budget left to CI's advisory). Remove's unmap-then-delete is two requests; a map by another owner in between still loses the credential (no server-side compare-and-remove; follow-up).

## M3 notes

- Previous PR #2301 merged at 18513a8c6 (passed by the orchestrator). `branch-start.sh 2301` printed `PREVIOUS-PR-OPEN: #2301 is UNKNOWN` (gh unauthenticated); the branch already held main plus the handover merge, used as is.
- Refusal reasons for a project prompt reuse the daemon-wide ones (`unknown_placeholder`, `unbalanced_brace`, same message text from `TemplateError`) plus `too_long`; `TokenFailure::Prompt(ProjectPromptRefusal)` carries them. Length counts characters (`chars().count()`), limit 8000, sent as `default_prompt_max`.
- Empty text or `null` clears the prompt (stored NULL). A non-empty text that renders blank for a worktree yields no prefill (it replaces the daemon template, D2).
- Audit: an edit is the existing `project.updated` event with `default_prompt` in its field list (never the text); data-model.md named a separate `project.default_prompt` event, not added.
- Prefill: `directory.rs` `project_prompt` reads the registry row by the catalog project's identity through `spawn_blocking`; a store failure is logged and the daemon template applies.
- Web: `ProjectPromptGroup.tsx` in the project card; the group hook moved to `useGroupSave.ts`. Mock: `defaultPrompt`/`defaultPromptMax`, same refusals; the mock keeps state in memory, so the Playwright spec does not reload.
- Local runs: `ws_project_prompt` 4 passed (first run red on a stale reason code, then green), core `prompt_template::project_prompt` 3 passed, jest settings/i18n/protocol 297 passed, `tsc` clean, Playwright chromium (installed Chrome via `PW_CHROMIUM_CHANNEL=chrome`) `settings-prompt` and `settings-project-card` passed; firefox, webkit and the kind e2e `tokens::project_prompt` (compiles, `cargo check -p micold-e2e --tests`) are left to CI. `scripts/api-types.sh --check` clean.
- Local gate: `scripts/gate.sh` fmt, clippy and `cargo nextest` (8114 passed) green at 9e3dc9f8b; the one failure is the `scripts/tests` autopilot case `facts: caps the callers shown and flags truncation` (git push negotiation in this sandbox; touches no file of this diff), so the gate did not record the tree. Installed `cargo-nextest` and `openssh-client` for the run; the first run caught a missing `v0012.sql` store-migration fixture, added. One `orchestrator_resume` timing flake passed alone.
- Reviews: no Agent tool in this unit. Review A: self-review of the diff only (no BLOCKER or MAJOR found); review B left to the orchestrator.

## M1 notes

- Previous PR #2278 merged at b7a7f81b6 (recorded by the M1 unit).
- T001 baseline: `scripts/api-types.sh --check` clean and `project_registry` tests passed on the handover head; the baseline build overlapped the first edits, so it is not a strict untouched-tree run.
- Deviation: an empty `update_project` patch still adds a row (the "add by identity" button needs it); the "save racing a forget" case is tested as "a save after the forget keeps its setting placed nowhere and does not bring the placement back".
- Deviation: the kind restart case (T011) is in `crates/micold-e2e/tests/tokens/registry_sync.rs`, not `tests/restart`: only the tokens suite installs the store and a daemon sidecar. Kind and Playwright could not run in the cloud unit (no cluster, browser download blocked); CI runs them.
- `migrate_daemon.rs`: a row the connect reconcile created first now still gets the migrated repository URL and default branch (fills only empty fields), found by `ws_migration`.
- `project_registry::mapping_survives_restart` now expects the empty unplaced TOOL row to be swept on start (data-model.md *prune_empty_unplaced*).

- CI fix (kind, part 2): `tokens::migration` expected the repository placed on daemon 0 only after its migration; since AddProject now places rows (FR-001), both API clones are placed before migration, so it now asserts both daemons once each and still one row. `tokens::registry_sync` waited for `online` right after the kill and passed on the stale status (forget refused `offline`); it now waits for the drop, then online. The ops/restart failures later in the log are the seeded-breakage matrix (expected). Next run: both pass; the job hit its 30-min timeout (was 28.5 before the full restart case), raised to 40; `tokens::stateless` restart_task got an EOF twice: its client socket sat idle past the orchestrator's 40 s `ws::IDLE` while daemon-0 came back (kubelet back-off is longer now that registry_sync restarts it twice before); it now asks on a fresh connection, and `local-stack-kind.test.sh` failed twice in `no sign-in link`: `start_stack` returned once both forwards started and the TERM beat the link minting (#2272 race, not M1); it now also waits for the `web client` line.

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Root cause (sync bug)

Settings lists the orchestrator project registry (`project_registry`), not the sidebar's daemon projects. `AddProject`, `AddProjectUrl`, `ForgetProject` in `crates/micold-daemon/src/orchestrator/ws.rs` never touch it; rows come only from `migrate_daemon.rs`, manual add by identity, token mapping. `OrchestratorProjects.tsx` loads once (reloads only on token change). Spec FR-001..FR-007.

## Handover

M3 PR #2302 squash-merged 2026-12-09 (b705fe6d5) under jaro's standing approval after review B (orchestrator, passed). CI needed a lint fix (unused import) and one rerun of the flaky real-stack e2e `structured-default.spec.ts:70` (new-session shortcut); mutants advisory red. Open from M3: D2 (project prompt replaces, not appends) provisional; audit event is `project.updated` with `default_prompt` field, not `project.default_prompt` as data-model.md names. Next: M4 in a fresh thread via `/speckit-autopilot resume`, branch from main and fetch this handover branch. Units lack Agent tool in cloud: orchestrator runs review B.

## Close

Close unit 2026-12-09 (cloud, low effort, orchestrator alone): every task in tasks.md is ticked; each milestone had a passing review B. `speckit-tdd-verify` and `speckit-converge` were not run (cloud thread, no Agent tool in units); M4 notes tests were written beside the code, not red first. The MCP-removal race was not fixed: it needs a server-side compare-and-remove (a new request flag in `client_api/messages.rs`, the orchestrator store, the client and a kind e2e that cloud cannot run), more than a small fix.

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

- MCP server removal is two requests (`map_project_upstreams` without it, then `remove_upstream_credential`); a map of the same credential by another project in between still loses its token. Fix: a server-side remove-if-unmapped (or unmap-and-remove in one request) refused when another project maps it, with a kind e2e.
- D2 (per-project default prompt replaces the daemon-wide default rather than appending) is still provisional, pending jaro.
- Audit event for the default prompt is `project.updated` with a `default_prompt` field, not `project.default_prompt` as data-model.md names; align one with the other.
- `speckit-tdd-verify` was not run for this epic (see *Close*).

- `scripts/autopilot/plan-drift.sh` path regex lacks `ts|tsx|js|jsx` and `(`/`)` (Expo route groups), so every client path reports UNPLANNED (found in M2 review B).

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
