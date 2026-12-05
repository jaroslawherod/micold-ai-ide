# Autopilot ledger — #2061 web-desktop-parity

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Web client (apps/client, packages/protocol) must become the full replacement for the removed iced desktop app (#2048 / #1959); today read-only; must create, send to and end sessions; i18n required; check latest npm/crates versions before adding deps. labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2061
- **Worktree branch**: claude/project-thread-r4lisq
- **Started**: 2026-12-01
- **Phase**: milestones
- **Next step**: merge M6a3b #2166 (ready, reviews done; protocol 101; M6c3 #2164 takes 102); M6c3 (T260–T265: new-worktree prefill, raw events, spawn tree) and T219 (durable, readable setup command), each in a fresh unit; M6a2b (T217 row tag, T218 failure notification) waits on jaro's decision (recommended: build both); then close-out.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2060 | previous run on branch | merged | 2021582 |
| #2063 | M1a | merged | f22161c |
| #2064 | M1b | merged | 1e70bce |
| #2065 | M1c | merged | d375596 |
| #2066 | M2 | merged | ea1c114 |
| #2067 | M3a | merged | 8bfb855 |
| #2068 | M3b | merged | 84e149b |
| #2069 | M3c | merged | 3fe3a70 |
| #2070 | M3d | merged | cba3ffd |
| #2073 | M3e | merged | af03aee |
| #2076 | M4a | merged | 570d239 |
| #2078 | M4b | merged | 46e80de |
| #2084 | M4c1 | merged | 08379c01c |
| #2085 | M4c2 | merged | e10a0ec |
| #2087 | M4c3a | merged | 5800c80 |
| #2092 | M4c3b | merged | 9ed7f82 |
| #2095 | M5a | merged | 8077b96 |
| #2101 | M5b | merged | 0dd8962 |
| #2104 | M5c | merged | 5151a11 |
| #2105 | M5c2 | merged | 40fec77 |
| #2107 | M5d | merged | e8466aa |
| #2108 | M5d2 | merged | 27d022b |
| #2111 | M5e | merged | a087637 |
| #2112 | M5e2 | merged | 5367216 |
| #2113 | M5e3 | merged | 071ae0b |
| #2114 | M5e4 | merged | 5b523f6 |
| #2118 | M5e5 | merged | 907086d |
| #2124 | M5e6a | merged | b7f8647 |
| #2125 | M5e6b | merged | 0d65d9a |
| #2127 | M5f1 | merged | 644abd5 |
| #2132 | M5f2 | merged | ece789e |
| #2133 | M5f3 | merged | da18aeb |
| #2134 | M5g1 | merged | 20a366f |
| #2135 | M5g2 | merged | ba9aa6c |
| #2137 | M5g3a | merged | f6c3a99 |
| #2140 | M5g4 | draft | — |
| #2143 | M6b | merged | a007266 |
| #2147 | M6a1 | merged | 0c2b7d7 |
| #2150 | M6c1 | merged | 647c4dd |
| #2156 | M6a3 (read side) | merged | aa14595 |
| #2155 | M6c2 | merged | c48c35a |
| #2152 | M6a2 | merged | 03679d5 |
| #2165 | M6a2b | open | — |
| #2166 | M6a3b | merged | 9d0c4ef |
| #2062 | design (spec, plan, tasks) | merged | 7aa73ba89 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1a | T001–T011 | full | daemon byte log, protocol types, authz (tests only) | #2063 | merged f22161c |
| M1b | T012–T016 | full | orchestrator session control + terminal over WS (tests only) | #2064 | merged 1e70bce |
| M1c | T017–T030 | full | web client UI + e2e: start, type, resize, scrollback, end | #2065 | merged d375596 |
| M2 | T031–T042b | full | rename, paste, switching, lost connection, resume proof | #2066 | merged ea1c114 |
| M3a | T044, T046–T050 | full | structured backend: create, follow transcript, send prompt (tests only) | #2067 | merged 8bfb855 |
| M3b | T051–T054 | full | client transcript and composer, e2e | #2068 | merged 84e149b (review B CLEAN) |
| M3c | T055–T057 | full | permission prompts and effort | #2069 | merged 3fe3a70 (review B CLEAN) |
| M3d | T058–T060 | full | attention list and notifications, usage and subagents, prompt pictures | #2070 | merged cba3ffd |
| M3e | T042a, T061–T063 | full | terminal carry-overs (restart reset, M1b review-A, LRU cap, test hook) | #2073 | merged af03aee (review B CLEAN) |
| M4a | T043, T064–T067 | full | projects and worktrees backend (add, forget, branches, create worktree, location status), busy note, e2e export | #2076 | merged 570d239 |
| M4b | T068–T071 | full | projects and worktrees in the web client | #2078 | merged 46e80de (review B CLEAN) |
| M4c | T072 | full | design pass done (plan.md *M4c design*); split M4c1 GitHub backend, M4c2 client, M4c3 Jira | — | D7 answered |
| M4c1 | T073–T075 | full | GitHub issue list/search and PR/CI/issue status over WS via the daemon's own `gh` (tests only) | #2084 | merged 08379c01c |
| M4c2 | T076–T079 | full | client issue picker, status badges | #2085 | merged e10a0ec |
| M4c3a | T080–T082 | full | Jira ticket list/search over WS via the daemon's own token file (tests only) | #2087 | merged 5800c80 |
| M4c3b | T083–T084 | full | client ticket picker; en+pl; stack e2e | #2092 | merged 9ed7f82 (review CLEAN) |
| M5 | T045 | full | design pass done (plan.md *M5 design*); split M5a-M5g | — | done |
| M5a | T085–T086 | full | quick switcher (Ctrl+K / Cmd+K), en+pl, pseudo e2e | #2095 | merged 8077b96 (review B CLEAN) |
| M5b | T087–T091 | full | back/forward (browser history), Alt+Up/Down session moves, breadcrumb, status bar, en+pl, e2e | #2101 | merged 0dd8962 |
| M5c | T092–T095 | full | design pass for M5c (plan.md *M5c design*); daemon settings read and switches over WS (tests only) | #2104 | merged 5151a11 |
| M5c2 | T096–T099 | full | Jira token save, label mapping over WS (protocol 91, tests only) | #2105 | merged 40fec77 |
| M5d | T100–T103 | full | settings in the web client (switches, PR status off, io_failed state, Jira token, label mapping, issue type from it) | #2107 | merged e8466aa |
| M5d2 | T104–T108 | full | GitHub token: per-daemon opt-in and token paste, used by the daemon's git, gh and add by URL (protocol 93) | #2108 | merged 27d022b |
| M5e | T109–T112 | full | design pass (plan.md *M5e design*: cut M5e daemon read, M5e2 web relay, M5e3 marks/PR diff/send, M5f client); daemon `ReviewRead` over the daemon wire (protocol 94, tests only) | #2111 | merged |
| M5e2 | T113–T115 | full | review comments web relay: `get_review`/`edit_review` over /api/ws, real and mock `OrchestratorApi` | #2112 | merged 5367216 |
| M5e3 | T116–T120 | full | design pass (plan.md *M5e3 design*: cut M5e3 working-tree marks and send, M5e4 PR diff); `ChangeIds` (protocol 95), web `set_reviewed`, `send_review`, marks in `review` | #2113 | merged 071ae0b |
| M5e4 | T121–T123 | full | design pass (plan.md *M5e4 design*: cut M5e4 daemon PR read, M5e5 web relay scoped to a PR); `PrChanges` (protocol 96, tests only) | #2114 | merged 5b523f6 |
| M5e5 | T124–T127 | full | design pass (plan.md *M5e5 design*: cut M5e5 PR files and marks over the web, M5e6 per-file PR diff, anchors, send); `list_pr_changes`, `set_reviewed` with `pr`, `current` on PR marks; no protocol change | #2118 | merged 907086d |
| M5e6a | T128–T130 | full | design pass (plan.md *M5e6 design*: cut M5e6a daemon reads, M5e6b web relay); `PrHead`, `PrFileDiff` (protocol 97, tests only) | #2124 | merged b7f8647 |
| M5e6b | T131–T133 | full | `pr_file_diff` relay, PR-anchored `add`, `send_review` with `pr`; en+pl | #2125 | merged 0d65d9a |
| M5f | T134 | full | design pass done (plan.md *M5f design*); split M5f1 working tree, M5f2 pull request, M5f3 drawer and hand marks | — | done |
| M5f1 | T134–T138 | full | working-tree review in the Changes view: marks, line comments, send; en+pl | #2127 | merged 644abd5 |
| M5f2 | T139–T142 | full | a pull request in the Changes view: source switch, PR files and diff, marks, anchored comments, send; en+pl | #2132 | merged ece789e |
| M5f3 | T143–T146 | full | review drawer and hand marks: drawer of all comments, Open to file and line, mark applied/answered, discard drafts, Shift+click ranges; en+pl; no protocol change | #2133 | merged da18aeb (review A/B r2 CLEAN) |
| M5g | T147 | full | design pass done (plan.md *M5g design*); split M5g1-M5g4 | — | done |
| M5g1 | T147–T150 | full | web view report: a session open in a focused browser window is read on its daemon (`report_view`, no protocol bump) | #2134 | merged 20a366f (review A/B r2 CLEAN) |
| M5g2 | T151–T154 | full | terminal links (new tab, noopener) and two panes side by side; file drop and pasted paths dropped (D11); en+pl; client only | #2135 | merged ba9aa6c (review A/B r2 CLEAN) |
| M5g3 | T155 | full | design pass done (plan.md *M5g3 design*); split M5g3a list/forget/reconnect, M5g3b add by enrollment | — | done |
| M5g3a | T155–T161 | full | daemon connections in the settings dialog: list with details, forget an offline daemon, reconnect (`list_daemon_details`, `forget_daemon`, `reconnect_daemon`; no daemon wire change); en+pl; mock e2e | #2137 | merged |
| M5g3b | (own pass) | full | add a daemon by enrollment: design pass found it is #1729/#1730's work (no network daemon transport, mTLS enrollment designed there); plan.md *M5g3b design* | — | moved to #1729 (D15; comment issuecomment-7419949161) |
| M5g4 | T162–T164 | docs | close SC-006: inventory audit in plan.md *M5g4: SC-006 sign-off*; no code; carries the M5g3b design commits | #2140 | PR open; 5 sign-off items open for jaro |
| M6a1 | T200–T204 | full | env-include settings | #2147 | merged 0c2b7d7 |
| M6a2 | T210–T216 | full | project setup command (review A r1 HIGH send_setup None wiped the daemon command, MEDIUM relay end not signalled → SetupReset; fixed; r2 CLEAN; sandbox_real_mise_setup test helper fixed for the first SetupChanged) | #2152 | merged 03679d5 |
| M6a2b | T217–T219, T221 | full | setup row tag, failure notification, durable readable setup command | #2165 | PR open, CI pending (D17 answered: build all three) |
| M6a3 | T220, T222–T225 | full | start script read side | #2156 | merged aa14595 |
| M6a3b | T226–T229, T241–T243 | full | edit the start script (daemon write message, protocol 101 + capability `startup-edit/1`, authz D1 may_drive) | #2166 | ready; review A r4 MINOR-ONLY, B r2 CLEAN |
| M6b | T230–T236 | full | large editor, commands palette (review A/B r1 minor, fixed) | #2143 | merged a007266 |
| M6c1 | T238, T250 | full | default prompt template setting | #2150 | merged 647c4dd |
| M6c2 | T254–T259 | full | plan usage status bar (planUsage test made clock-independent in #2152) | #2155 | merged c48c35a |
| M6c3 | T260–T265 | full | new-worktree prefill, raw events, spawn tree | — | not started |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | May every signed-in user run sessions on a daemon they can see (spec Assumption)? | yes (jaro, 2026-12-01); isolated in orchestrator/authz.rs may_drive (research R8) | user | spec.md Assumptions |
| D2 | spec | SC-006 lets a desktop inventory item be dropped with jaro's sign-off | assumed allowed, needs jaro sign-off per item | — | spec.md SC-006 |
| D3 | M2 | How is a session at the project root renamed, when R7 names a session by its location (WorktreeRename)? | It is not: refused `not_renamable`, the Rename action shows only for a worktree location; clearing sets the name back to the directory | unit | research.md R7; no session-rename message on the daemon |
| D4 | M2 | What does a session with no label yet send as `name`? | `""`; the client shows its translated "Untitled session" (was the English "New session") | unit | FR-013, SC-005 |
| D5 | M3 | Which epic goes next, and how big is it? | Structured agent sessions are M3 (US3), projects and worktrees move to M4; M3 split into M3a-M3e (milestones.md rule 3) | coordinator | plan.md *M3 plan* |
| D6 | M4 | How is M4 split, and where do issues, tickets and PR/CI status go? | M4a backend, M4b client, M4c issue/ticket/PR-CI with its own design pass (the desktop ran `gh`/Jira on the user's machine) | unit | plan.md *M4 plan* |
| D6b | M4c | Where do issue, ticket and PR/CI calls run? | On the owning daemon, relayed by the orchestrator; M4c split M4c1/M4c2/M4c3 | unit | plan.md *M4c design* |
| D7 | milestones | Which credential do GitHub and Jira calls use for the web? | A: daemon uses its machine's gh login and a Jira token file there; web never sends or sees a token (jaro, 2026-12-02) | user | answered 2026-12-02 |
| D8 | M5f2 | Which pull request does the Changes view offer, and does #2126 (GitHub reads to the orchestrator) change the client? | The one on the location's review row (`reviewStatus`); the client only calls `listPrChanges`, `prFileDiff`, `setReviewed`/`sendReview`/`editReview` with `pr` through `OrchestratorApi`, so moving the GitHub reads behind the orchestrator (PR #2131) changes no client code | unit | plan.md *M5f design*; issue #2126 |
| D9 | M5g | Does the daemon-connection and view-report design clash with #2126 (PR #2131: the orchestrator owns projects, tokens and project config; a daemon is stateless outside local mode)? | No, by rule: M5g adds no daemon-held project, token or per-client state; the view report is the orchestrator's own conversation (the daemon's `Views` map is per connection, in memory, unchanged); daemon registration stays orchestrator-owned (forget and reconnect act on the registry and the link, never on a daemon's files); M5g3's forget must also drop a daemon's placements once #2131's registry has them | unit | plan.md *M5g design*; PR #2131 (spec Q5, plan, contracts/client-api.md, work-order.md) |
| D10 | M5g | How does the web report what it has in view without a daemon change? | `report_view` over `/api/ws`; the orchestrator keeps one conversation per socket that sends `WindowView {focused: true, in_view}` after `Welcome` and stays open (the daemon keys views by connection); no protocol bump | unit | plan.md *M5g design*; `crates/micold-daemon/src/attention.rs` |
| D11 | M5g | Q-M5g-1: carry over dropping files onto a terminal? | Drop it (SC-006 sign-off): browsers give no file path; pasting text already works | user | decision card 2026-12-04 11:04Z |
| D12 | M5g | Q-M5g-2: how does the web manage daemon connections? | Also add by enrollment: list, forget, reconnect, plus orchestrator-side enrollment tokens so a new daemon is added from the web; M5g3 design must fit #2126 (orchestrator-owned registry, stateless daemon) | user | decision card 2026-12-04 11:04Z |
| D13 | M5g | Q-M5g-3: keep terminal split panes? | Two-pane layout, client only, no backend change | user | decision card 2026-12-04 11:05Z |
| D14 | M5g3 | Does M5g3 (daemon connections, enrollment) clash with #2126 (orchestrator-owned registry, stateless daemon)? | No. M5g3a adds nothing a daemon holds and no orchestrator project or token table; forget drops the registry record and its link (projects and sessions are listed from live links only, so none are left), and must also drop the daemon's placements in #2126's `ProjectEntry` registry write once it exists (`InProcess::forget_daemon` is the one place); reconnect only ends the link, the daemon's own dial loop relinks; enrollment (M5g3b) is checked before a link is accepted and leaves #2126's `migration/1` upload on the first link untouched; #2126's Owner-only `forbidden` replaces this feature's D1 in `authz.rs` only when its roles land; #2126's spec has no enrollment text, so M5g3b owns the token flow | unit | plan.md *M5g3 design*; specs/2126-orchestrator-github-tokens (spec Q5, plan, contracts/client-api.md, work-order.md, migration.md) |
| D15 | milestones | How should #2061 deliver "add a daemon from the web by enrollment" (D12), given that no daemon can link over the network today and enrollment is #1729's mTLS design? | Hand it to #1729 (option 1): no code in #2061; the web part (create, list, revoke enrollment tokens in the Daemons settings, en+pl) is added to #1729 by a comment; M5g4 records it as moved. (An earlier tap on option 2 was a misclick, undone.) | user | answered 2026-12-04 |
| D16 | milestones | SC-006 sign-off (plan.md *M5g4: SC-006 sign-off*, *Open for jaro*), category: dropping a desktop item needs jaro's sign-off (D2). Not blocking the M5g4 PR. Recommended for each: deliver what the desktop had unless noted. | Accept all recommendations: 1 accept sidebar as delivered; 2 add a milestone for start/env-include scripts and sandbox setup; 3 add a milestone for transcript selection/raw events, composer template/large editor, commands fallback, spawn tree, plan usage (check each first); 4 drop file tree; 5 drop orchestrator config, GitHub API base, container name from the web | user | answered 2026-12-04 |
| D17 | milestones | Setup row tag and failure notification (desktop items) — build or drop? | Build all three: the row tag (T217), the failure notification (T218) and the durable, readable setup command (T219) | user | decision card, relayed 2026-12-05 |
| D18 | M6a2b | Q-M6a2b-1: what happens to the kept setup command when the daemon's reply is lost? | A lost answer follows the user's intent: a clear also clears the kept command (F1), and a forget does not put the command back (F2). Fails safe: a command nobody asked for is never run | orchestrator | resolved from the design intent, not a user decision; recommended option A |
| D-M6a3b | M6a3b | Who may write a daemon's start script from the web, and which daemons may? | D1 `may_drive` (as every daemon write): a user who may drive already runs any command as the daemon's user in a terminal, so the script grants nothing new; reading the inline text is write access too. Container and pod daemons are not editable (their file is rebuilt by provisioning); a daemon with no file is not editable | unit | plan.md *M6a3b design* |

## Review rounds

- M6a3b (PR #2166) review A (code-review skill, high; this unit has no Agent tool, so no snapshot and no review B): r1 on 2c09ec551 (first run reviewed the main checkout by mistake; re-run on the branch): 6 important + 3 nit, all fixed in 4edc0f816 (relative `--config` made absolute; inline script before the file with rollback; no directory chmod, mode kept, symlink written through; timeout default is 300 s, not none; read-back from the written file; stale Edit answer; unreadable inline shown as its path; removal refused while `env_file` is set; inline file renamed `web-startup.sh`). r2 (scoped, fix diff) 6 important + 3 nit, all fixed in 90f507139 (File source naming the inline file kept; put-back keeps old bytes and mode, read errors refuse first, failed put-back logged; reads from the file on disk; client group keyed by daemon; `env_file_set` and `config_invalid` codes; owner kept via fchown; `owner_only::replace_with` reused, dir synced; `was_inline` falls back only on a parse failure). r3 (scoped) 2 important + 3 nit, all edge cases (a second spelling of the inline file through a symlinked dir or `..`; render's parse errors not split by key; refusal code from the first error; group kept separately or group bits cleared; read under the write lock), all fixed in 16ed401f7 with tests; judged MINOR-grade (no reachable path in the default layout), so no 4th round (round limit). Merge of origin/main moved the bump to 101 (#2126 took 100 with `MIN_COMPATIBLE_PROTOCOL_VERSION` 97): variants appended last, sent only to a daemon announcing `startup-edit/1` (test `an_older_daemon_is_not_asked`). Part 2 (code-review skill in forked context; still no Agent tool): review A r4 on the merge 8044afa6f's resolution (`git show --remerge-diff`): MINOR-ONLY, 5 nits fixed in e98ccfba3 (an older daemon refused before any Welcome; `takes_work_orders` reuses `announced`; postcard rationale removed from plan.md and version.rs: control frames are JSON tagged by name; refusal lists in api.ts and plan.md complete; T227 capability path). Review B r1: 2 MAJOR (no drift-M6a3b.md; no red evidence) + 3 MINOR; fixed in 410357bf5/bd292807a (drift note, plan-drift clean; red runs after the fact by mutation and against origin/main recorded in cycle-log; Verify step `--test main protocol_roundtrip`; inline file by any spelling via `same_file`, test seen red first; mock refuses `not_permitted`); F5 follow-up. B r2 scoped CLEAN (2 MINOR: symlink case declined, counts fixed prose only). Local checks: fmt, clippy core+daemon `-D warnings`, client typecheck, `startup_edit` 13, `ws_startup`+`ws_work_orders` 7, protocol jest 191, startupScript 11, all green; full gate left to CI. Visual pass: not run (no Playwright browsers in this cloud container); CI's web client job runs the mock e2e.
- M5g1 round 1 (A correctness, B conformance, run by the orchestrator on snapshot d4263793e541db2c319c79ecc1e5d70e2c821ff3:1468aba8969d9d65fc44e10e6c2d3875011bf19e): A F1 MAJOR fixed (the relay conversation sends `Hello` build `orchestrator-view`; `Views::set_relay_view` keeps it out of `focus_order` and the notice targets; unit tests in `attention.rs`), A F2 MINOR fixed (unit test: withdrawn report and closed socket stop counting), A F3 MINOR declined (below); B F1 MAJOR fixed (cycle-log rows T148-T150 and A r1, red runs observed), B F2 MAJOR fixed (`drift-M5g1.md`; `plan-drift.sh` clean), B F3 MINOR fixed (header cites T148; the no-new-needs-you rule is the daemon's own `is_in_view`, pointed at in the header). Round 2 (scoped, sonnet): the orchestrator runs it, this unit has no Agent tool.
- M5f3 round 1 (A high, B conformance, on fc3eb4872): fixed A F1 (failed list carries `pr`), F2 (answer note only while sent), F3 (range rebuilt at Save), F4 (pending Open dropped on manual switch, file pick, close), F5 (notes reset on location/close), F6 (discard closes only on success, error shown), F7 (STATUS shared); B F1 cycle-log rows, F2 `drift-M5f3.md`, F3 e2e: `cd apps/client && pnpm web:export:mock && PW_CHROMIUM_CHANNEL=chrome pnpm exec playwright test changes.spec.ts --project=chromium` = 7 passed. Re-run: jest 691, eslint, tsc, api-types --check. CI "web client" on fc3eb4872 failed only in the known `tests/sidebar/latency.test.tsx` timing flake (untouched file, not changed).
- M5f3 review A and B: not run, this unit has no Agent tool (no fresh-context subagent); the orchestrator should run them on the PR diff. Self-checked: jest 686 (all), eslint, tsc, api-types --check, mock e2e changes.spec.ts chromium (Chrome channel) 7 passed incl. a real-browser Shift+click.

- M5e6a review A (code-review high, forked) r1: F1 important (diff and head from different commits on a push between reads) fixed with `pr_moved`; F2 nit large file fixed (`force_large`, `TooLarge`); F3 nit missing tests fixed; F4 nit `now_secs` duplicate replaced by `unix_secs`; F5 pre-existing (non-UTF-8 PR file shows as lossy text, `GhCli::diff` decodes lossily) left as follow-up. Fixes small and tested: no r2. Review B (orchestrator, sonnet): CLEAN, one minor (not_in_pr checked before pr_moved; harmless).

- M5e5 review A (code-review high, forked skill) r1: 3 important (unbounded serial PR reads; stale answer after timeout; cap makes marks stale), 3 nits; all fixed (bounded 10 s, stop on non-refusal failure, `not_listed`/unknown past cap, root refused early, doc comment, `ask` helper reused). r2 on the fix commit: F1 (refusal stopped later reads) fixed with red test; F2 declined (see Declined); F3 i18n en+pl for `not_changed`/`not_listed`/`pr_too_large` fixed. No r3: remaining were fixed with tests. Review B (orchestrator, sonnet): CLEAN, one minor (not_in_pr checked before pr_moved; harmless).

- M5c2 review A (code-review high, snapshot 35e44758:54869ed9): 1 important (concurrent token writes), 6 nits; fixed F1-F5, F7 (lock, read-back under lock, no-dir remove, contract codes, reuse `read_token`, trimmed labels); F6 declined. Review B: not run, this unit has no Agent tool.
- M5d review A+B (orchestrator, one reviewer): MINOR-ONLY, F1-F6 fixed

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| M1b code (A, opus high) | 1 | M1b diff | 3ee44ac | 52349da:3ee44ac | CLEAN; minors F1-F3 logged as M2 follow-ups |
| M1b conformance (B, sonnet) | 1 | M1b diff | 3ee44ac | 52349da:3ee44ac | CHANGES: F1 drift-M1b.md written; F2 tdd/cycle-log.md (red not run, stated); F3 noted in drift; F4 T042a/T042b added. Re-review pending |
| plan+tasks | 1 | plan.md, tasks.md | 4a67aa2 | — | findings 1-5 applied (M1 split into M1a/M1b/M1c, plan table matched, TDD red/green split, i18n tasks T022-T023, authz regression + pinned versions), re-review pending |
| spec | 2 | spec.md | dce70d1 | — | passed (per orchestrator) |
| spec | 1 | spec.md | 32df015 | 32df015340b63b927182c5e6b6c8118165276db2:20215827172c4734346067d51c7686dbff5e4cc0 | findings F1-F6 applied, re-review pending |
| A | 1 | full | 3ee44aca48e19acc0df162801c545d87992475b9 | 52349dae8b95f5a56dd87beab43d65c0ebf0cf23:3ee44aca48e19acc0df162801c545d87992475b9 | CLEAN |
| B | 2 | scoped | d998d8f4d9af7e178a30558a556b8e47f7026f67 | - | CLEAN |
| M2 A (code-review high) | 1 | M2 diff | 94a0e0a | d375596:94a0e0a | CHANGES: F2 paste markers stripped (+test), F3 preventDefault, F4 focus on show, F5 lane keyed by epoch fixed; F1, F8 declined (R7); F6, F7 deferred |
| M2 A | 2 | M2 diff | 8e97990 | - | CHANGES: F1 all ESC/CSI stripped from pastes (red run logged), F2 cycle-log hash; UI relabelled "Rename worktree" (en+pl) per coordinator |
| M3d A (code-review) | 1 | M3d diff | 85f8d81 | - | CLEAN; 3 MINOR fixed: base64 size checked before decoding, Composer attach reads current pictures, attention visible-page test |
| M3d B (conformance) | 1 | M3d diff | 85f8d81 | - | CHANGES: cycle log (M3d section), user guide (attention, usage, pictures), duplicate ledger row fixed; web diff coverage 77.6% fixed with files/notify/close tests |
| M3d B | 2 | fix diff | 23f6e12 | - | CLEAN |
| M3a A (code-review high) | 1 | origin/main...33b00ad | 33b00ad | f25ab80:33b00ad | 4 important, 3 nit: fixed 1 (follow before first start), 2 (end marker -> reset), 3 (send with patience, not try_send), 4 (contiguous seq else reset), 5 (replace transcript only on success), 6 (refusal reason mapped); 7 declined |
| M2 B (conformance) | 1 | M2 diff | 94a0e0a | d375596:94a0e0a | CHANGES: F1 cycle-log M2, F2 drift-M2.md, F5 user guide written; F3 T041 waits on CI; F4 deferred to M3 |
| M3a B (conformance, sonnet) | 1 | M3a diff | 0b1fc03 | ea1c114:0b1fc03 | CLEAN; minors F1-F3 carried to M3b follow-ups |
| M3b A (code-review high) | 1 | M3b | 3d205036cf8ca3d99c1eadf12d19e1e136862bca | f97328c:c5b863f | CHANGES: F1 early entries kept, F3 code-only refusals, F4 offline notice fixed; F6-F9 minors fixed; F2 declined (D1); F5 deferred |
| M3b A | 2 | M3b | 3d205036cf8ca3d99c1eadf12d19e1e136862bca | - | CHANGES: refusal code/reason split, reopen after refusal on reconnect, stale early entries dropped and capped, needs-update notice, list numbering |
| M3b A | 3 | M3b | 3d205036cf8ca3d99c1eadf12d19e1e136862bca | e5481cd92d51247559ec1823510ef930d609aeaa:3d205036cf8ca3d99c1eadf12d19e1e136862bca | MINOR-ONLY: unknown code fallback, early cap keeps oldest, nested list numbering fixed; 2 pre-existing and 1 nit logged as follow-ups |
| M3c A (code-review high) | 1 | M3c | f2046e554 | 84e149b:f2046e554 | CHANGES: F1 2 s deadline for plan approval/effort (fixed: 30 s); nits fixed: answered card stays disabled, picker shows unknown level, earlyPrompts cap, fake CLI --additional-mcp-config, pushed helper reuse; card remount when its tool call arrives late deferred |
| M3c A (code-review medium) | 2 | M3c fix diff | b12732039 | f2046e554:b12732039 | CHANGES: terminal set_effort must reach the daemon (fixed: per-call structured_only) |
| M3c A (code-review medium) | 3 | M3c fix diff | 83f2d2939 | b12732039:83f2d2939 | CHANGES: early resolutions cap must keep the newest (fixed, reverting round 2's nit); 2 nits declined. Round limit reached |
| M3e A (code-review high) | 1 | M3e diff | 913d01876 | cba3ffd:913d01876 | CHANGES: F1 log gone before reader saw close now follows the respawn or ends; F2 terminal closes while its daemon is offline and resumes from `next` when back (client); F3 full control queue waits 2 s then closes the terminal (`busy`), no spliced input; F4 respawn wait follows `Restarting` (up to 60 s); F6 dead terminals pruned before the cap; F7 poll helper shared. F5 (transcripts keyed by raw string) pre-existing, logged |
| M3e A (code-review medium) | 2 | fix diff | 26eab2835 | 913d01876:26eab2835 | CHANGES: F1+F2 control send no longer waits on the socket loop (try_send; full queue closes the terminal `busy`, the client reopens from `next`); F3 offline note shown at mount and when shown offline; F5, F7 comment fixes. Declined: F4 (60 s wait while Restarting: a failed respawn is re-counted each 250 ms tick and gives up within the budget, which drops the primary and ends the stream), F6 (only `online` can stream; offline/needs-update cannot) |
| M3e A (code-review medium) | 3 | fix diff | b26885529 | 26eab2835:b26885529 | CHANGES: F1+F3+F4 client no longer reopens on `busy`: it closes the stream, takes no more input (no splice, no reopen loop) and the busy note stays; showing the session again reopens from `next`. Declined: F2 (try_send at 256 queued controls; waiting blocks the socket loop, round 2). Logged: F5 needs-update daemon shows the connection-lost note. Round limit reached |
| M4a A (code-review high) | 1 | M4a diff | 7181ffe90 | 1190fba01:7181ffe90 | CHANGES: F1 create_worktree answered from its own task (socket keeps serving during the 5 min wait); F2 add_project deadline 30 s; F3 relative path refused `invalid_path`; F4 OperationOk/Error matcher shared (`operation`) by create, rename, operate |
| M4a A (code-review medium) | 2 | fix diff | e38f353c1 | cf86eb8f0:e38f353c1 | CHANGES: F1+F2 creates held in a per-socket JoinSet (aborted with the socket, at most 2 in flight, a third refused `busy`), a lost reply logged; F5 `..` refused and the path rebuilt from its parts; F6 contract gives each add step 30 s. Declined: F3, F4 (below). Panic in a create task leaves the client to its timeout (logged) |
| M4c3a A (code-review) | 1 | M4c3a diff | PR #2087 | - | CHANGES: F1 listing held to a 25 s budget (a page starts only while 10 s fits; cut short = complete:false); F2 slow-paging budget test; F3 encoded credentials redacted too; F4 body-read TimedOut -> timed_out; F5 generic refusal text on the wire, detail to daemon log |
| M4b A (code-review high) | 1 | M4b | 62a0ca812356417888c974826d274fa6eead274e | 6f1b6a4fc:d6b912393 | CHANGES: preselected worktree not in feed fell back to first location; picked daemon swapped when offline (both fixed); 7 nits fixed |
| M4b A (code-review medium) | 2 | M4b fix diff | 62a0ca812356417888c974826d274fa6eead274e | 09f4ff946:1f2040341 | CHANGES: add dialog stuck when picked daemon gone; waiting note for any missing pick; actions shown while disconnected; session lost if closed mid-start (all fixed); 3 nits fixed |
| M4b A (code-review medium) | 3 | M4b fix diff | 62a0ca812356417888c974826d274fa6eead274e | ed0e2ef4c:ed0e2ef4c | CHANGES: default daemon/location could still move when offline (pinned); stale blocked pick sent after reload; old branches after failed reload; dialogs ignore lost connection (all fixed, not re-reviewed). Round limit reached |
| M4c1 A (code-review high) | 1 | M4c1 diff | f630c4f | fb8dfc1b4:f630c4f70 | CHANGES: PR status opt-in ignored, search marked complete, serial issue reads, fmt (all fixed); 5 nits, 4 fixed, 1 declined |
| M4c1 A (code-review medium) | 2 | M4c1 fix diff | e9044b3 | f630c4f70:e9044b3 | CHANGES: PR-off refusal hid issue state; unbounded parallel gh (both fixed: PR part left out while off, issue reads 6 at a time, deduped); nits fixed |
| M4c1 A (code-review medium) | 3 | M4c1 fix diff | c0a28a3 | e9044b3:c0a28a3 | CHANGES: issue reads could pass the 30 s deadline (12 s budget added); all-failing issue reads hidden with PR off (now refused with their reason); off vs none indistinguishable (`pull_requests`/`issues` flags added); nits fixed. All fixed, not re-reviewed: round limit reached |
| M5a A (code-review high, forked) | 1 | origin/main...470e367 | 470e367 | - | CHANGES: 2 important (rows past ~7 unreachable: window of 8 follows the pick + count line; -1 pick after an arrow on an empty list: clamped), 5 nits fixed (arrows preventDefault, shortcut skips a taken key, daemon name with >1 daemon, label without shortcut, ledger). Fixes not re-reviewed |
| M4c1 B (conformance, sonnet) | 1 | M4c1 diff | 65a855f | - | CHANGES: F1-F5 docs fixed |
| M5b A | 1 | origin/main...dc9be2f | 621947ae5a73cc23cf7be32cffb3542fc45ab9e3 | 3437351916ddf2b5733c8dbb31028396505d3a44:dc9be2ffbae84fba3ba58e07696eb18986e4216d | CHANGES |
| M5b A | 2 | fix-diff | 621947ae5a73cc23cf7be32cffb3542fc45ab9e3 | 23af90abeb335058af205a96a29b2f61feb2463e:bd7dd6c07233736e89207de7738fe1698a595de1 | CHANGES |
| M5b A | 3 | fix-diff | 621947ae5a73cc23cf7be32cffb3542fc45ab9e3 | - | CHANGES |
| M5c A+B | 2 | 2104 | e9315bdc2eae68ab4c5362f1d8019348a4ba77e2 | fix-diff | MINOR-ONLY docs-only fixes (drift-M5c.md, T094 wording) applied; no round 3 |
| M5c2 B | 1 | 2105 | - | - | MINOR-ONLY (F1 tests, F2 contract, F3 comment) fixed |
| A code-review high | 1 | M5e2 | 96915144fa094c4124ead4bfdd5c12effe850412 | ea0a90b8:01d01d0f | CHANGES: F1-F3 MAJOR and F4-F6 MINOR fixed; round 2 pending |
| B conformance | 1 | M5e2 | 96915144fa094c4124ead4bfdd5c12effe850412 | ea0a90b8:01d01d0f | CHANGES: F1-F3 MAJOR and F4 MINOR fixed; round 2 pending |
| A+B re-review (sonnet) | 2 | fix diff 01d01d0f..96915144 | f246515a8adbae46845dfeeab0549c65b17d4cc7 | f246515a8adbae46845dfeeab0549c65b17d4cc7 | CLEAN |
| M5e3 A | 1 | M5e3 | 98c5bc5a3b8b28a07ed2c6d1b4f7214a4f5398b7 | 1fe5a3feea40d4fd3d7f57cb5d5540385609a11b:98c5bc5a3b8b28a07ed2c6d1b4f7214a4f5398b7 | CHANGES F1 F2 F3 fixed (re-run; the earlier CLEAN was an empty 12 s review, replaced) |
| M5e3 B | 1 | M5e3 | 4955c7c0211d1854bd691b52ad2d80622f581890 | 1fe5a3feea40d4fd3d7f57cb5d5540385609a11b:98c5bc5a3b8b28a07ed2c6d1b4f7214a4f5398b7 | MINOR-ONLY F1 F2 fixed, prose only |
| M5e3 A (code-review, scoped) | 2 | fix diff 98c5bc5..4b6865726 | 4b68657268debd58697d2f84dd2ec4e151247c88 | 5b220bb06aa28628e153f3ac465341f574138b5b:7d041960c87a69f14a5bad1a402749a82f590c56 | CLEAN |
| A | 1 | M5f1 | 8784725c21c9fc5bbd4cd6bdf17da37595c3c62c | 20f874e7cc4aa5775bf2a88142151d650ce2c3cf:3fe23617d1e2ec8e51a976fc48fa28ec5ca66498 | CHANGES fixed |
| A | 2 | M5f1 | 169373ad9f60c884e17c42854f490da3dd4fb1ea | 1814c8aede199c86fc045db561b06dabb52d1795:8784725c21c9fc5bbd4cd6bdf17da37595c3c62c | CHANGES fixed |
| A | 3 | M5f1 | c049cb9fbc86843338407ee08276ea981226ee0c | 81ef99e0ba1a7a0e4a5e4755e997221ee5bc6c28:169373ad9f60c884e17c42854f490da3dd4fb1ea | CHANGES fixed (2 declined), not re-reviewed: round limit |
| A | 3 | M5f2 | 22c0b3fcf18dd49baa951a94bd55a3ef3644e8e1 | f6182215c20ac06ad16e2ef884de53e711d37836:db795983cfd0cbe1d1ba8faacdc74466c3af8038 | MINOR-ONLY nits fixed |
| B | 2 | M5f2 | 22c0b3fcf18dd49baa951a94bd55a3ef3644e8e1 | 6d79dc45d501a7f73b34f2a0f8a284e2c5881340:857338fafeb0efcbe8f1f7f3755697b7c55b4faf | CLEAN round 2 on fix diff 857338faf..705a0b655 |
| A | 2 | 2133 | 6879367ba46328526ebdf019032e3dd77b2fbdb5 | - | CLEAN |
| B | 2 | 2133 | 6879367ba46328526ebdf019032e3dd77b2fbdb5 | - | CLEAN |
| A+B (scoped) | 2 | 2134 | 58fc33fdf28487804d305852859fff904790678e | dcf4097f7bb9c8e1d8514075c3b0065815dc17b2:58fc33fdf28487804d305852859fff904790678e | CLEAN (2 minor: set_relay_view duplicates set_view body; structured.spec.ts drift line added) |
| A | 1 | M5g2 | bdb3afbb1adec0f454159120f4c9acc1fb556645 | 84954eccb1dc3b813856bdbd48a9be2a8a9567d6:3f491f728065aa266f811747b8d4ab5d6b4fd218 | CHANGES: F1 MAJOR, F2 F3 MINOR, all fixed |
| B | 1 | M5g2 | bdb3afbb1adec0f454159120f4c9acc1fb556645 | 84954eccb1dc3b813856bdbd48a9be2a8a9567d6:3f491f728065aa266f811747b8d4ab5d6b4fd218 | CHANGES: F1 MAJOR fixed, F2 MINOR fixed |
| A | 2 | M5g2 | cc09388cb8bc8f46acd18fa7b84cd1552acb0c00 | 7122590293167eaffc927a1c329b7ccfae318dbd:cc09388cb8bc8f46acd18fa7b84cd1552acb0c00 | CLEAN (scoped, sonnet; F1-F3 fixed) |
| B | 2 | M5g2 | cc09388cb8bc8f46acd18fa7b84cd1552acb0c00 | 7122590293167eaffc927a1c329b7ccfae318dbd:cc09388cb8bc8f46acd18fa7b84cd1552acb0c00 | CLEAN (scoped, sonnet; drift note and real-popup e2e) |
| A | 1 | M5g3a | 65cc6b3e387b8492aeeebfa8bd64501419198169 | c10ddf861c95dd245908bd90d3affc250e09b664:0d729ecdd5330c023c57452c967570194faaa034 | CHANGES: 3 MINOR (mock parity, reconnect no-op test, reset_link bool), all fixed |
| B | 1 | M5g3a | 65cc6b3e387b8492aeeebfa8bd64501419198169 | c10ddf861c95dd245908bd90d3affc250e09b664:0d729ecdd5330c023c57452c967570194faaa034 | CHANGES: F1 MAJOR milestone entry, F2 MAJOR cycle-log, F3 MINOR ledger, all fixed |
| B | 2 | M5g3a | 65cc6b3e387b8492aeeebfa8bd64501419198169 | diff 0d729ecdd:65cc6b3e3 | CLEAN (scoped, A minors confirmed fixed) |
| A | 3 | M6a2b | ec911040ce87a0956d78e7ef05c6f409414bf281 | e5eee66d0f6af7d99dbbf6a0999d55cbb4b30787:4c962f8c5eef85d0d121dd6f646826e82d4dd721 | CHANGES fixed after the last counted round, not re-reviewed (round limit) |
| B | 2 | M6a2b | ec911040ce87a0956d78e7ef05c6f409414bf281 | deb4440e00408305dde8eb86f6046a703a4336ec:ecbe8de96608c93f104bb5baa65b4970c77c9a8b | MINOR-ONLY (both fixed) |
| A | 4 | 2165 | 19b4eb9e9c80e18abe7c0d7475401f2e6dfc45e3 | 58e0cccf9c7cdd84366192110794a366600b3884:19b4eb9e9c80e18abe7c0d7475401f2e6dfc45e3 | CHANGES 2 important (round cap, escalated) |
| A | 5 | 2165 | 07852d2bd92e4ada557f450d792c07aec0dfb642 | b79884540f50926210242f43c769920dd818dd9e:07852d2bd92e4ada557f450d792c07aec0dfb642 | pending (no Agent tool in this unit; scoped to 73a2b766d..07852d2bd, sonnet re-review) |
| B | 3 | 2165 | 07852d2bd92e4ada557f450d792c07aec0dfb642 | b79884540f50926210242f43c769920dd818dd9e:07852d2bd92e4ada557f450d792c07aec0dfb642 | pending (no Agent tool in this unit; same diff) |
| A | 5 | 2165 | 07852d2bd92e4ada557f450d792c07aec0dfb642 | b79884540f50926210242f43c769920dd818dd9e:07852d2bd92e4ada557f450d792c07aec0dfb642 | MINOR-ONLY (fresh reviewer; F1 clear-on-lost-ack untested, F2 dropped-lock waiter window harmless) |
| B | 3 | 2165 | 07852d2bd92e4ada557f450d792c07aec0dfb642 | b79884540f50926210242f43c769920dd818dd9e:07852d2bd92e4ada557f450d792c07aec0dfb642 | CLEAN (fresh reviewer; MINOR: clear-on-lost-ack untested) |
| M6a3b A (code-review high) | 3 | M6a3b | 16ed401f760b86f71bc5beee0190ee5d386452a8 | - | MINOR-ONLY: r3 edge findings fixed in 16ed401f7; merge 8044afa6f (protocol 101, capability gate) not reviewed |
| M6a3b B (conformance) | 1 | M6a3b | 8044afa6fe338a1f6a780f4e280f5b45d52b0f77 | - | superseded by the B rows for 2166 below |
| A | 4 | 2166 | 6a8e6083c0636ec03526044537d252dd627d5ba9 | d7f0ddfa27d14c85f5f39ef8c325e8d0d6e7cc36:6a5bfee154859b5d7995f4a9d49fc6a7321f7a69 | MINOR-ONLY: merge 8044afa6f resolution (protocol 101, startup-edit/1 gate), 5 nits, all fixed in e98ccfba3 (refused before welcome, one capability lookup, postcard rationale and refusal lists corrected) |
| B | 1 | 2166 | 6a8e6083c0636ec03526044537d252dd627d5ba9 | 98b37ab79105a33ee02fb27296abc00d557ba0e5:e98ccfba33a3a25d7cfdbf4ceb6cb6c0bcc06487 | CHANGES: F1 MAJOR drift note, F2 MAJOR red evidence, F3-F4 MINOR fixed, F5 MINOR follow-up |
| B | 2 | 2166 | 6a8e6083c0636ec03526044537d252dd627d5ba9 | cf0e558c7adf584c2d61206f041ebc8e3098d166:bd292807a56e2fd7089ea48c2d3d8ba4869cfdcf | CLEAN (scoped; r1 fixes hold; 2 MINOR: symlink case declined, counts fixed prose only) |
- M5b review A (code-review, forked): r1 4 important + 4 nit (Alt+Arrow swallowed by xterm; shortcut fired in text fields/dialogs; raw pushState behind expo-router; deep link lost its query through sign-in; ended-session entry; refocus; stale status counts; duplicated keydown hook), all fixed. r2 3 important (double push, fast requests marked history, other query params dropped) + nits, fixed. r3 3 important (new session closed by the gone-replace; pending-queue settle; stuck dedupe) + nits: fixed by telling Back/Forward from `popstate` and replacing only a listed-then-dropped session. Round limit reached: r3 fixes not re-reviewed.
- M5b review B: not run, no Agent tool in this unit.
- M4c2 review A (code-review high, forked) round 1 on 9e5fbd4: 3 important, 5 nit. Fixed: refresh every 3 min and stop after lasting refusals (F1); failure worded "GitHub status unavailable" (F2, daemon part in follow-ups); last reading kept through a passing failure (F4); state reset on change (F5); ASCII-first slugify (F6); re-pressing the issue radio keeps the pick (F7); branch name input shared (F8). Declined: F3.
- M4c2 review B: not run — this unit had no subagent (Agent) tool; the orchestrator should dispatch it on the PR.
| M5c A | 1 | origin/main...f1b14575 | - | e0c14a47:f1b14575 | CHANGES (F2, F3 fixed; F1 declined) |
| M5c B | 1 | origin/main...f1b14575 | - | e0c14a47:f1b14575 | CHANGES (F2 named paths in T093/T095, F3 cycle log, F4 deferred in T095; F1 as A) |

- M5e plan review + review B (opus, round 1, #2111): MINOR-ONLY (T112 tests for set text/delete/sending, lib tests for `Reviews::read`, split Verify, M5e2 note on marks) all fixed. Earlier: code-review skill ran (medium) and returned no findings text. Design is small (one read message, no new mechanism).
- M5e2 round 1 (A code-review high at ea0a90b8:01d01d0f, B conformance): A F1-F3 MAJOR fixed (edit_review 70 s timeout, a read failure after a stored edit is `internal`, not a refused edit; mock refusals and Sent-only mark and quote length as the daemon), F4 (Sent/mark ws test), F5 (pr 0 refused), F6 (Verify via build-lock/mise) fixed. B F1 cycle-log rows added (red not possible for the Sent/mark reads, stated), F2 ws test added, F3 drift-M5e2.md, F4 this note. Round 2 pending.
- M5e3 round 1 (snapshot 1fe5a3feea40d4fd3d7f57cb5d5540385609a11b:98c5bc5a3b8b28a07ed2c6d1b4f7214a4f5398b7): A code-review high CLEAN; B conformance CHANGES: F1 drift-M5e3.md added; F2 cycle-log red-run waiver with reason (prose/evidence only, no code change).
- M5e4 round 1 (#2114, A code-review + B conformance): A CLEAN, F1 MINOR fixed (`ids` capped with `files`). B CHANGES: F1 cycle-log M5e4 rows (compile red; `github_disabled` red waived), F2 `### M5e4` milestone block and drift-M5e4.md, F3 `map_files` visibility named in drift, F4 `github_disabled` lib test added.
- M5f1 round 1 (A code-review high at 20f874e7cc4aa5775bf2a88142151d650ce2c3cf:3fe23617d1e2ec8e51a976fc48fa28ec5ca66498): 3 important + 6 nit, all fixed with tests (card a11y on native, editor closed by another save, Refresh dropped an open editor, Refresh during a write skipped, no re-read while sending, busy kept across locations, stale mark not removable, count total, moved comment shown under the wrong line).
- M5f1 round 2 (A code-review high, scoped to the fix diff, at 1814c8aede199c86fc045db561b06dabb52d1795:8784725c21c9fc5bbd4cd6bdf17da37595c3c62c): 4 important + 3 nit, all fixed with tests (editor state lifted into DiffView so a moved line or comment keeps its text, poll waits for a read in flight, CRLF quotes, reset on location only, count past listed files, Show anyway loads).
- M5f1 round 3 (A code-review high, scoped, at 81ef99e0ba1a7a0e4a5e4755e997221ee5bc6c28:169373ad9f60c884e17c42854f490da3dd4fb1ea; last counted round): 3 important (F1, F2 declined; F3 fixed), 1 nit (F4 fixed), 3 pre-existing (F5, F6 fixed; F7 declined). Round-3 fixes not re-reviewed (round limit), as M5b; listed in Follow-ups.
- Review B M5f1 round 1 on 22904b45:3719ce6: CHANGES (F1 MAJOR drift note, F2 MINOR heading name, F3 MINOR e2e not runnable locally: CI runs it); F1/F2 fixed.
- M5f2 round 1 (A code-review high, at c975f0a1ea87c6f22e862b57a3da890e5180ddee:0369c86a0310f97f3eb0b0843d2086972758f455): 3 important (Refresh dropped the PR source while the status re-read; editor carried across sources; anchor taken at Save, not when the line was read), 2 nits (silent no-anchor add; refusal kept across sources); all fixed with tests.
- M5f2 round 2 (A code-review high, scoped to the fix diff, at ec492798f501588d19018013537d9fa6ec620e56:489b4c26c6e8ce73b043e04adcc89fa12fb9110f): 1 important (a write's refusal set after the source switch), 3 nits (stale editor update after leaving, reopened editor kept the old head, untested no-head path), 1 pre-existing (editor not keyed by location); all fixed, tests for F1, F3, F4.
- M5f2 round 3 (A code-review high, scoped, at f6182215c20ac06ad16e2ef884de53e711d37836:db795983cfd0cbe1d1ba8faacdc74466c3af8038): nits only (clean). Fixed: source ref set at commit, noHead wording, probe fixture reused, trailing newlines. Not fixed (Follow-ups): an editor-open counter against a slow save closing a reopened editor on the same line; tests for the stale-update guard and the location key.
- Review B M5f2 round 1 (conformance, forked code-review run with the rubric: this unit has no Agent tool) on 6d79dc45d501a7f73b34f2a0f8a284e2c5881340:857338fafeb0efcbe8f1f7f3755697b7c55b4faf: CHANGES (F1 MAJOR stale-update guard and location key untested; F2 MINOR renumbered PR untested; F3 MINOR guide wording on PR status off); all fixed, F1 with tests seen red. Verify: 116 passed, tsc clean; plan-drift: none.
- M5g2 round 1 (A code-review high, B conformance, run by the orchestrator on snapshot `84954eccb1dc3b813856bdbd48a9be2a8a9567d6:3f491f728065aa266f811747b8d4ab5d6b4fd218`): CHANGES both. A F1 MAJOR fixed (the other pane opens its session on `pointerdown` on `term.element` or `keydown` in its textarea, not on textarea focus, so a window refocus opens nothing; `focus` true->false calls `terminal.blur()`, so Back from a pressed companion leaves it unfocused; Switching tests + e2e check after Back). A F2 MINOR fixed (no companion unless its daemon resolves). A F3 MINOR fixed (`wide` prop: no Side by side and no split in the narrow layout; test). B F1 MAJOR fixed (`drift-M5g2.md`). B F2 MINOR fixed (link e2e observes a real popup, served by `context.route`, with `window.opener` null). Checks at bdb3afb: jest session+terminal 74 passed, eslint, tsc, mock e2e terminal.spec.ts + navigation.spec.ts chromium (Chrome channel) 5 passed. Round 2 (scoped, sonnet) on the fix diff: owed, run by the orchestrator.
- M6a2b round 1 (A code-review high on origin/main...9b0a8f2cc): 5 important + 2 nit. Fixed with tests seen red: F1 a refused or lost follow stayed refused for a joining reader (`follows.ts` `retry`, `follows.test.ts`); F2 a forgotten project kept its setup command (`forget` clears it, `forget_daemon` drops the daemon's rows; `forgetting_a_project_forgets_its_setup_command`, `db::setup` lib test). Fixed: F4 store written before the daemon, put back on a daemon refusal; F5 an unreadable store no longer fails a run or a worktree creation (logged, nothing sent). Declined: F3, F6, F7 (*Declined review findings*).
- M6a2b round 2 (A code-review medium, scoped to 9b0a8f2cc..4c962f8c5, snapshot e5eee66d0f6af7d99dbbf6a0999d55cbb4b30787:4c962f8c5eef85d0d121dd6f646826e82d4dd721): 7 code findings, 2 ledger. Fixed: a setup change and a send are serialized (`setup_lock`); only a daemon refusal puts the kept command back (a timeout keeps the new one, sent again by the next run); an unreadable `before` no longer fails the save; `forget` clears the kept command before `ProjectRemove` and fails whole when it cannot; a joining reader retries only a loss or a passing refusal (timeout, unavailable, internal), before it reads, so it sees one state (`follows.test.ts` case added). Declined: the ledger's #2163 row and *Next step* (*Declined review findings*).
- M6a2b review B round 1 (conformance, forked code-review run with the rubric; snapshot deb4440e00408305dde8eb86f6046a703a4336ec:ecbe8de96608c93f104bb5baa65b4970c77c9a8b): CHANGES, 4 MAJOR + 4 MINOR. Fixed: F1 the put-back on a daemon refusal removed (the daemon always acks `ProjectSetupSet`, so it was unreachable), `forgetting_a_daemon_forgets_its_setup_commands` added (red seen); F2 the e2e's second save waits for the save to finish; F3 the stack e2e `setup.spec.ts` passed locally in Chromium (Chrome channel, 3 runs; Firefox and WebKit left to CI); F4 cycle-log rows for every review-A test; F5 plan.md and the contract give the store-first order, the lock and forgetting; F6 `follows.test.ts` in drift-M6a2b.md; F7 tasks.md heading. Not fixed: F1's `setup_lock` and unreadable-store paths (*Declined*), F8 MINOR (a shared row-tag primitive; `SetupTag` uses Paper's `Text` as `ReviewBadges` does).
- M6a2b round 3 (A code-review medium, scoped to 4c962f8c5..52d9854c6, last counted round): 4 important + 1 nit, all fixed in the next commit, not re-reviewed (round limit, as M5f1): a clear goes to the daemon before the store (nothing kept is ever sent, so an undelivered clear must leave the old command kept); `forget` takes the project's setup lock, reads the kept command, clears it, and puts it back when `ProjectRemove` fails; one lock per daemon and project (`setup_locks`), the project looked up under it, so a forget in flight is not undone and a slow daemon stalls no other; a change answers the command it kept. Checks after the fixes: see the PR body.

## Declined review findings

- M6a3b B r2 F1 (MINOR, `same_file` also treats a symlink from elsewhere to `web-startup.sh` as the inline script): declined. That symlink names the daemon's own inline file, which the web edit owns; showing it as inline text and removing it on a move off is the same as for the plain spelling, and review A r3 asked for one spelling of the inline file.
- M5g1 A r1 F3 (MINOR, one daemon conversation per socket instead of one per focus change): declined. It needs `report_view` to return a long-lived handle the socket updates, i.e. a trait and `ViewHandle` redesign across `OrchestratorApi` implementations, for a cost that is one cheap `Hello`/`Welcome` per focus change (focus changes are rare, human-paced). Revisit if #2126's stateless-worker work reshapes conversations.

- M5e5 review A r2 F2 (per-read budget, cancel or cache in-flight daemon `gh` reads for mark currency): declined for M5e5; the 10 s overall bound is the chosen trade-off (comments answer in time); the daemon keeps a timed-out `PrChanges` running. Follow-up: cache PR ids per head commit on the daemon (M5e6 has the head commit).

- M5c2 review A F6 (MINOR, `SecretText` repeats the redacting wrapper): declined; a wire type is declared in protocol/messages.rs for the schema hash (as `PresentedToken` notes), and a shared generic would change `PresentedToken`.

- M5c A F1 / B F1 (read-only token refused `update_settings`): no read-only token exists; D1 `may_drive` is visibility (authz.rs), so a seen daemon may be driven. Covered instead: a foreign write is `not_permitted` and d1's settings stay unchanged.
- M1a review A nit: `refuse_drive` answers a failed directory list with a typed `internal` error instead of closing the socket; a write keeps the socket open on purpose (declined).

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | A | F1 rename renames every session in the worktree | Intended by research R7 (desktop parity: rename is the location's display name, `WorktreeRename`); a per-session override needs new daemon persistence R7 ruled out. User guide says sessions in one worktree share the name. |
| M2 | A | F8 renaming to exactly the dir name drops the override | `WorktreeRename` stores display_name == dir_name as "no override"; the visible label is identical either way. |
| M3a | A | F7 follow request unanswered when the connection has no frame sender | The connection is closing then, and the orchestrator's conversation with it goes too; its deadline bounds the wait. |
| M3a | A | F2 (part) follower not told when another client deletes the session | The follow task holds the session's event stream, so the broadcast never closes (as for desktop viewers); the client closes the transcript on the session's feed `remove` (M3b, T051). The end marker covers a failed follow task. |
| M2 | A | F6 visited terminals never released (LRU cap) | Deferred to M3 (minor; hidden terminals hold no open stream since T038). |
| M3b | A | F2 read-only viewers lose structured content (open_transcript is a write request) | D1: every signed-in user may drive sessions; a daemon a user does not see is not in their snapshot at all, so no user can read a session yet be refused its transcript. |
| M2 | A | F7 `.xterm` test hook in production | Deferred to M3: the stack e2e runs the production build, so gating needs a build flag; hook exposes only the page's own terminal. |
| M2 | B | F4 M1b review-A F1-F3 still open | Deferred to M3 (see Follow-ups: needs a client "daemon lost" event). |
| M3c | A r1 | Card remounts (loses typed message) when its tool call entry arrives after the prompt | Deferred to M3d: rare ordering, no answer is lost; needs draft state lifted into TranscriptState. |
| M3c | A r2 | Early resolutions should keep the oldest like earlyPrompts | Declined in r3: the newest resolutions are the ones that still settle prompts the open lists. |
| M3c | A r3 | Terminal set_effort answered `refused` though the daemon kept it | Declined: the daemon's own contract (#1554 FR-010); the web picker is shown only for structured sessions. |
| M3c | A r3 | No ws test for terminal set_effort | Declined: daemon behaviour covered by structured_effort.rs; the relay passes it through unchanged. |
| M4a | A r2 | F3 replies on one socket no longer in request order while a create_worktree runs | Contract says so; the daemon serialises catalog writes itself, and a worktree created for a project forgotten meanwhile is git's own worktree, listed again if the project is re-added. |
| M4a | A r2 | F4 `operation` takes the first OperationOk of REQ whatever its result | The daemon answers each correlated request once; REQ is unique on a conversation of one operation. |
| M4c1 | A r1 | nit: `ReadingFailure::Passing` → `github_failed`, not `offline` | Passing also covers an unreadable answer; `github_failed` is retryable too, and RateLimited keeps its own code |
- M4c2 review A F3 (issue type from the daemon's own label mapping and GitHub issue type): the wire `IssueRow` carries neither; the client mirrors the default mapping and the gap is in *Follow-ups* (M5 settings).
- M5f1 A r3 F1 (a hung review read stops the sending poll): every `RealOrchestratorApi` request times out (`requestTimeoutMs` 10 s), so a read always settles and clears `reading`.
- M5f1 A r3 F2 (count includes marks on reverted files): contracts/review-ws.md: a working-tree mark is `current: false` once the file is no longer changed, and only current marks are counted.
- M5f1 A r3 F7 (an `orchestrator` change mid-write): `ApiProvider` keeps one `Api` for its life (`useState(() => api ?? choose())`), so `orchestrator` never changes under a mounted view.
- M6a2b A r1 F3 (the kept command overwrites one set on the daemon elsewhere): the desktop is gone (#2048) and the orchestrator is the only writer of a daemon's setup command (plan.md *M6a2 design*); keeping it durable is what D17/T219 asked for.
- M6a2b A r1 F6 (nit: notify while the page is visible): the desktop raised the notification whatever was in view, and the row tag is parity with it; the notification needs the user's permission.
- M6a2b A r1 F7 (nit: a ref assigned during render in `Sidebar.tsx`): the same latest-callback pattern as `AttentionList` and `SetupTag`; a discarded render only points it at a project group as new as the one committed next.
- M6a2b A r2 ledger items (#2163 row, *Next step*): origin/main's ledger has no #2163 row (the round diffed two commits of this branch), and *Next step* is the orchestrator's line while M6c3 and M6a3b run in parallel on the same ledger; this unit touches only M6a2b's lines.
- M6a2b B r1 F1 (no test for `setup_lock` and for an unreadable store not failing a run): the lock is a defensive serialization whose race needs a daemon that stalls `ProjectSetupSet` mid-flight, and the read failure needs a SQL store that fails on demand; neither fixture exists, and both paths are a few lines read by reviews A r2 and B.

## Handover

- 2026-12-05: M6a2b D18 fix committed (07852d2bd) on PR #2165, origin/main merged (73a2b766d). Done: a clear clears the kept command whether or not the daemon answered (F1); forget does not put it back (F2); `setup_locks` entries dropped on forget; `forget_setups` takes the project locks; tests: `a_forget_the_daemon_fails_does_not_put_the_setup_command_back` (red seen against the put-back), two `directory.rs` lock unit tests (written with the fix, no red run); F1 has no test (the daemon always acks `ProjectSetupSet`, so a lost ack has no fixture). Checks: ws_setup 8 passed, lib setup_lock 3 passed, fmt, clippy -D warnings (micold-daemon all targets). This unit had no Agent tool, so review A round 5 and review B (scoped, sonnet) did NOT run: pending rows recorded. Next: the orchestrator runs both on `git diff 73a2b766d..07852d2bd -- crates specs/2061-web-desktop-parity/plan.md`, records the verdicts, merges after CI.

- 2026-12-05: M6a3b #2166 part 2: review A r4 on the merge (MINOR-ONLY, fixed), review B r1 CHANGES (fixed), r2 CLEAN; PR marked ready. Previous PR #2163 merged 37a7f6b. `ClientMsg::WorkOrder` mid-enum checked: not a wire break (control frames are JSON). Next: orchestrator waits on CI and merges #2166.
- 2026-12-05: M6b #2143 a007266, M6a1 #2147 0c2b7d7, M6c1 #2150 647c4dd, M6a3 read side #2156 aa14595, M6c2 #2155 c48c35a and M6a2 #2152 03679d5 merged. Open: D17 (M6a2b T217 row tag, T218 failure notification) waits on jaro, recommended build both. Next: M6c3 (T260–T265), M6a3b (T226, needs daemon write message, protocol bump, authz) and T219, each in a fresh unit; then close-out. Follow-ups: flaky core CA test reported to #1729; sandbox script-path check (feature 035) open.
- 2026-12-04: M5g4 (T162–T164) written: plan.md *M5g4: SC-006 sign-off*, tasks.md, spec.md SC-006 pointer, user guide pointer to #1729; carries the M5g3b design commits. Docs only; gate: specs-only check. No review subagent (the unit had no Agent tool): the orchestrator may run one on the PR diff. Next: merge, jaro's five sign-off items, close-out.
- 2026-12-04: M5g3b closed without code: jaro chose to hand enrollment to #1729 (D15); web part added to #1729 by comment https://github.com/jaroslawherod/micold-ai-ide/issues/1729#issuecomment-7419949161. Design commits are on this branch, unmerged. Next: M5g4 in a fresh thread with /speckit-autopilot resume (continue on this branch; set Worktree branch).
- 2026-12-04: M5g3b design pass (plan.md *M5g3b design*) stopped on Q-M5g3b-1/2 (*Open escalation*): no network daemon link exists (#1730) and enrollment is #1729's mTLS design. No code, no PR. Previous PR #2137 merged f6c3a99. Next: orchestrator asks jaro; then continue per the answer in a fresh unit.
- 2026-12-04: M5g3a merged #2137 f6c3a99 (CI green; mutants advisory cancelled). Review A r1 CLEAN + 3 MINOR, B r1 2 MAJOR + 1 MINOR, all fixed in 65cc6b3e; B r2 scoped CLEAN. Next: M5g3b in a fresh thread with /speckit-autopilot resume (branch from this ledger commit; set Worktree branch).
- 2026-12-04: M5g3a review round 1 fixed on PR #2137: A F1-F3 (mock refuses `daemon_online` only when online and always has `lastSeen`; the offline-reconnect test drops the daemon so the no-op path is reached; `reset_link`'s false is accepted, commented) and B F1-F3 (`### M5g3a` and `### M5g3b` under *Milestones* in tasks.md, `drift-M5g3a.md`, cycle-log rows with red evidence, ledger). Checks: `ws_daemons` 3 passed, jest daemons 6, protocol 172, eslint, tsc, scripts/gate.sh fmt+clippy; Rust workspace tests left to CI (cargo-nextest missing). Next: orchestrator runs scoped round 2 on the fix diff, CI, merge; then M5g3b, M5g4.
- 2026-12-04: M5g3a (T155–T161) built: Rust `Registry::forget`/`reset`, `Hub::reset_link`, three client API requests, client Daemons section, en+pl, mock e2e (2 passed). Local: jest 718 (one i18n list updated), eslint, tsc, `ws_daemons` 3 passed, core lib tests pass, scripts/gate.sh fmt and clippy (see PR body); Rust workspace tests left to CI (cargo-nextest missing). No Agent tool here: reviews A and B are for the orchestrator. Next: orchestrator opens the PR from the body file, runs reviews A and B, CI, merge; then M5g3b (own design pass: enrollment) and M5g4.
- 2026-12-04: M5g2 merged #2135 ba9aa6c (CI green). Review A r1 1 MAJOR (pane focus after Back) + 2 MINOR, B r1 1 MAJOR (drift note) + 1 MINOR, all fixed in bdb3afb; r2 scoped A+B CLEAN. Next: M5g3 in a fresh thread with /speckit-autopilot resume (branch from this ledger commit; set Worktree branch).
- 2026-12-04: M5g2 r1 fixes pushed on PR #2135 (bdb3afb): A F1-F3, B F1-F2 (see *Review rounds*). Next: scoped round 2 of A and B on the fix diff (snapshot in the unit's return), CI, merge.
- 2026-12-04: M5g2 (T151–T154) built at 3f491f7: design pass (plan.md *M5g2 design*), `@xterm/addon-web-links` 0.12.0 (latest on npm, no peer deps) with `openLink` (`noopener,noreferrer`, http(s) only), two panes side by side (`TerminalPanes.tsx`, pair in a zustand store), en+pl, mock e2e `terminal.spec.ts`, user guide, bundle check allows the addon. Checks: jest 706 passed, eslint, tsc (client, protocol), mock e2e chromium 37 passed (Chrome channel; Firefox/WebKit not installable here, CI runs them), bundle check clean; no Rust changed, Rust gate left to CI. gh unauthenticated: PR not opened (body: the unit's return). Next: orchestrator opens the draft PR, dispatches reviews A and B on the snapshot above, CI, merge; then M5g3.
- 2026-12-04: jaro answered Q-M5g-1..3 (D11 drop file drop, D12 add daemons by enrollment, D13 two-pane terminal). Next: M5g2 in a fresh thread with /speckit-autopilot resume.
- 2026-12-04: M5g1 merged #2134 20a366f (CI green; mutants advisory cancelled). Review A r1 1 MAJOR (relay stole desktop notices) + B r1 2 MAJOR fixed; stack e2e US3-3 race fixed in the test; r2 scoped CLEAN. Q-M5g-1..3 asked as decision cards (recommended: drop file drop, list/forget/reconnect daemons only, two-pane terminal). Next: M5g2/M5g3 in a fresh thread with /speckit-autopilot resume once answered.

- 2026-12-04: M5g1 review round 1 fixed (see *Review rounds*), pushed to #2134. Next: the orchestrator runs scoped round 2 (A and B, sonnet) on `review-snapshot.sh diff d4263793e541db2c319c79ecc1e5d70e2c821ff3:1468aba8969d9d65fc44e10e6c2d3875011bf19e`, records verdicts, CI, merge.
- 2026-12-04: M5g design pass done (plan.md *M5g design*, T147; cut M5g1-M5g4) and M5g1 (T147–T150, web view report) built; local checks in *Follow-ups not done*. Next: the orchestrator opens the PR (body file returned by the unit), runs reviews A and B (this unit had no Agent tool), asks jaro the Q-M5g questions in *Open escalation*, then M5g2 and M5g3 in fresh threads.
- 2026-12-04: M5f3 merged #2133 da18aeb (CI green). Review A r1 4 MAJOR + 3 MINOR, B r1 3 MAJOR, all fixed in 6879367; r2 (A+B scoped) CLEAN. Next: M5g design pass in a fresh thread with /speckit-autopilot resume.
- 2026-12-04: M5f3 merged #2133 da18aeb (CI green). Review A r1 4 MAJOR + 3 MINOR, B r1 3 MAJOR, all fixed in 6879367; r2 (A+B scoped) CLEAN. Next: M5g design pass in a fresh thread with /speckit-autopilot resume.
- 2026-12-04: M5f2 merged #2132 ece789e (CI green). Review A r3 MINOR-ONLY, B r2 CLEAN. #2126 overlap in D8. Next: M5f3 in a fresh thread with /speckit-autopilot resume.
- 2026-12-04: M5f2 (T139–T142) done: review A 3 rounds (r3 nits only), review B r2 CLEAN. Local gate: scripts/gate.sh ran fmt and clippy (core, workspace) green, then stopped at `cargo nextest` (not installed); no Rust in this diff, so the Rust tests are left to CI. Client: jest 674 (one known sidebar latency timing flake, passed on re-run), eslint, tsc, api-types --check, mock e2e changes.spec.ts (chromium via Chrome channel, 6 passed). Next: CI and merge, then M5f3.
- 2026-12-04: M5f1 merged #2127 644abd5 (CI green). Review B r1 CHANGES (drift note, task paths) fixed in 3dfc569, docs only, not re-reviewed. Next: M5f2 in a fresh thread with /speckit-autopilot resume.
- 2026-12-03: M5e6b merged #2125 0d65d9a. Review A CLEAN (minor anchor text fixed), B CHANGES (red-run waiver, drift notes) fixed in ae4041f. CI: sidebar latency.test.tsx timing flake (257 ms > 100 ms, untouched file) passed on one re-run. Next: M5f design pass in a fresh thread with /speckit-autopilot resume.
- 2026-12-03: M5e5 merged 907086d. M5e6 split: M5e6a (#2124, daemon `PrHead`/`PrFileDiff`, protocol 97) open; M5e6b next (tasks T131–T133 written).
- 2026-12-03: M5e5 merged #2118 907086d (PR file list + reviewed marks, no protocol change). Review A r2 clean, B r1 fixed. Next: M5e6 design pass (per-file PR diff with head commit, protocol 97; PR-anchored comments; send).
- 2026-12-03: M5e4 merged #2114 5b523f6 (protocol 96: daemon PrChanges). Reviews A/B round 1 fixed, round 2 CLEAN. Mutants advisory red. Next: M5e5 design pass.
- 2026-12-03: M5e3 merged #2113 071ae0b (protocol 95: ChangeIds; web set_reviewed, send_review, marks). Mutants job timed out (advisory). Next: M5e4 design pass.
- 2026-12-03: M5e3 review A round 1 re-run on 98c5bc5: CHANGES. F1 MAJOR get_review failed whole on an unreadable ChangeIds read, now marks `current` unknown with a warn; F2 set_reviewed path validated before the git read; F3 mock refuses malformed paths `invalid_input`. Round 2 (scoped, fix diff) owed: this unit has no Agent tool.
- 2026-12-03: M5e3 cut by its design pass: this PR does working-tree marks and send; M5e4 (own pass) does the pull request diff and everything scoped to a pull request.
- 2026-12-03: M5e2 merged #2112 5367216 (web review relay). Next: M5e3 design pass.
- 2026-12-03: M5e merged #2111 a087637 (protocol 94). Next: M5e2.
- 2026-12-03: M5d2 merged #2108 27d022b (protocol 93; #2098 took 92). Next: M5e design pass.
- 2026-12-03: M5b review B findings F1-F2 fixed (terminal focus on stale active, status bar with no snapshot), with tests. F3 reverted: it raced new sessions (opened before the snapshot lists them, broke the real-stack e2e); listed under Follow-ups not done.
- 2026-12-03: M5a merged #2095 8077b96 (CI green, review B CLEAN, 3 minors in Follow-ups). Next: M5b in a fresh thread.
- 2026-12-02: M4c3a merged #2087 5800c80 (Jira reads moved to protocol 90: #2081 took 89). Review A r1 fixed (25 s budget), r2 MINOR-ONLY (test timing margin tight; body-read error not redacted, low risk). Next: M4c3b in a fresh thread, then M5.
- 2026-12-03: M5e6a merged #2124 b7f8647. Next: M5e6b (T131–T133) in a fresh thread with /speckit-autopilot resume.

None.

## Open escalation

None.

## Follow-ups not done

- M6a3b: checked `ClientMsg::WorkOrder` mid-enum (#2126): not a wire break. Control frames (`ClientMsg`/`DaemonMsg`) are always JSON, externally tagged by variant name (`protocol/codec.rs`); postcard carries only grid frames and on-disk history/events/queues, none of which hold a `ClientMsg`. Variant position does not matter; the capability gate is what keeps a 97-99 daemon from an unknown name. Closed.
- M6a3b review B r1 F5 (MINOR): the Start script group offers Edit before it knows the daemon is editable (learned only on Edit); a container/pod daemon shows Edit, then the read-only note. Fix: carry `editable` on `get_startup` or fetch it on load.
- M6a3b local checks ran as root in a cloud container: `settings_write_is_logged`, `settings_refuses_save_over_failed_read` (micold-core, permission-based) and `session_extras::a_signed_commit_succeeds_with_the_delivered_key` (no `ssh-keygen`) fail here on untouched code; CI is the check.
- micold-core `orchestrator::ca::tests::a_tampered_csr_is_refused_as_a_bad_signature` (from #2153/#1729) is nondeterministic (MalformedCsr vs BadCsrSignature); reported to #1729.
- Sandbox script-path check (feature 035) still open.
- M5g2 (pre-existing, found by its e2e): each `router.push` of `?session=` mounts the home page anew, so the kept terminals of T063 (`visited` in `SessionContent`) do not survive a session switch in the real app; only the shown session's xterm exists. `router.navigate` keeps the page but breaks Back (navigation.spec.ts). The M5g2 pane pair is in a store to survive it.
- M5g2 (pre-existing): xterm's text draws above a dialog's backdrop (seen with End session and the Side by side dialog).
- M5g1 review r2 (MINOR): `Views::set_relay_view` (attention.rs) copies `set_view` except the focus_order push; extract a shared store helper. e2e US3-3 no longer exercises the navigate-away withdrawal (covered by viewReport.test.tsx).
- M5g1 CI e2e `structured.spec.ts` US3-3 (red on 1468aba89): cause is the view report racing the agent's instant permission request (the daemon still counts the session in view until the withdrawal on leaving lands, so no attention is raised). The test now makes the window unfocused first (the real "elsewhere"); not run locally (real stack needs a browser export), CI is the check. Red-first not shown locally for this test.
- M5g / #2126: PR #2131 makes the orchestrator own projects, GitHub tokens and project config and the daemon stateless outside local mode. M5g1 touches none of it (D9, D10). M5g3 (daemon connections) must be re-read against #2131's merged `contracts/client-api.md` and `contracts/work-order.md` before it starts: *forget a daemon* must drop its placements in the new registry, and *connect a daemon* meets the migration upload on first link. Do not add daemon-held project, token or per-client state.
- M5g1 (cloud): review A and B not run, this unit has no Agent tool (no fresh-context subagent); the orchestrator should run them on the PR diff. The real-stack e2e (needs the EXPO_PUBLIC_E2E export and a browser) was not run in the cloud: add one case to `apps/client/e2e/` stack specs if CI shows a gap (an unread session cleared by opening it).
- M5g1 local checks (cloud, no mise/nextest): `scripts/gate.sh` fmt and clippy (core, workspace, -D warnings) green, then stopped at `cargo nextest` (not installed); `cargo test -p micold-daemon --test orchestrator` 307 passed (incl. ws_view, red first: `unknown_type`), `cargo test -p micold-core client_api` green, `api-types.sh --check` current; client jest 696 passed, eslint, tsc, protocol jest 169 + tsc. Playwright not run (no visible change). The rest of the workspace tests are left to CI.
- M5g1: the report is sent per socket for the one session in the pane; two browser windows on one account each report their own session (two sockets), as two desktop windows did.

- M5f2 (A r3 nit): a slow save that resolves after the user left and reopened an editor on the same line closes the new one (needs an editor-open counter).
- M5f2 / #2126 overlap: PR #2131 moves GitHub reads, tokens and project config to the orchestrator; the Changes view's pull request reads go only through `OrchestratorApi` (`listPrChanges`, `prFileDiff`, `reviewStatus`), so only the relay behind them moves (D8).

- M5e6a review A F5 (pre-existing): `GhCli::diff` decodes `gh` output lossily, so a non-UTF-8 pull request file is a text diff of U+FFFD, not `NotUtf8`.

- M5e5 local checks (cloud, no mise/nextest): scripts/gate.sh fmt + clippy -D warnings clean, stopped at nextest; cargo test --workspace --no-fail-fast green except the pre-existing root/env failures (settings unreadable-file x3, leftover cleanup x2, signed commit, worktree unremovable path) and `mcp_create_worktree::ten_concurrent_creates_of_one_branch_leave_one_worktree` (failed once under the full run, passes alone); ws_review 10 passed; client lint, typecheck, jest (protocol + i18n) 250; api-types current. scripts/tests left to CI. Review B not run (no Agent tool).
- M5d local checks (cloud, no mise/nextest): Rust untouched; client lint, typecheck, jest, protocol tests; Playwright (installed Chrome) pseudo + axe pass. Reviews A/B run by the orchestrator.
- M5d: GitHub API base and container name not shown (needs a daemon protocol field); GitHub tokens proposed as M5d2 (plan.md *M5d design*).
- M5d: the closed M4c2 follow-up (issue type from the daemon's mapping) is done for issues and tickets; the client still mirrors the default only as a fallback.
- M5c: reviews A and B not run (no Agent tool in this unit); the orchestrator runs them on the PR. Local checks (cloud, no mise/nextest): fmt, clippy -D warnings (core, daemon, all targets) clean; ws_settings 2 passed, orchestrator ws_ 70 passed, core client_api 52 + schema 5 passed; api-types regenerated and --check current; client typecheck clean. Red evidence: contract round-trip failed before the types (T093); ws_settings written before the relay but first run after it.
- M5c: GitHub API base and container name are daemon.toml keys, not `SettingsSet` settings; M5d decides whether the web shows them read-only.
- M5b review A round-3 fixes not re-reviewed (round limit).
- M5b review B F3 (a ?session id missing from the first snapshot should count as gone): reverted to the `listed`-ref behaviour, since the fix raced a just-started session and replaced it back to the Overview; needs a way to tell a new session from a gone one.
- M5a review B CLEAN (3 minor, not fixed): pseudo e2e Enter assertion weak (overview-pane buttons exist without a session); switcher filter matches " / " separators and daemon name; Ctrl+K opens over other dialogs.
- M5a: review B not run (no Agent tool in this unit); orchestrator ran it: CLEAN. Local checks (cloud, no mise, no cargo-nextest): Rust untouched; scripts/gate.sh fmt+clippy clean, stopped at nextest; client lint, typecheck, jest 467, web diff coverage 100% (45/45); Playwright chromium pseudo+smoke+screenshots passed.
- M5a: the M5 follow-ups (daemon label mapping, `pull_requests:false` on a failing issue read, web view report) are not in M5a: they sit in M5c/M5d/M5g.
- M4c1 local checks (cloud, no mise/nextest): fmt, clippy -D warnings clean; cargo test --workspace --no-fail-fast green except the pre-existing root/env failures (settings unreadable-file x3, leftover cleanup x2, signed commit, worktree unremovable path); client typecheck; api-types regenerated. Review B not run (no Agent tool in this unit).
- M4c3a local checks (cloud, no mise): fmt, clippy -D warnings (core, daemon) clean; ws_jira, jira_reads, client_api, core `main` green except the 2 pre-existing root settings failures; api-types regenerated. Reviews A/B not run: this unit has no Agent tool.
- M4c3a: an unpaged Jira listing can take up to 10 s per page against the relay's 30 s deadline (desktop's cap, 100 per page); a very large project may time out as `timed_out` at the orchestrator. M4c3b may lower the cap if seen.
- M4c3a diff coverage: server.rs TicketList non-repo reject (2 lines) and directory.rs "no ticket list" else-arm left uncovered: neither is reachable through the WS without a race; the rest is now tested.
- M4c2 must show `pull_requests: false` as "PR status off" (daemon setting, default off), not "no PR"; web settings arrive in M5.
- M4c1: GitHub reads await on the socket loop (30 s deadline), as create_session does.
- M4c2: the daemon refuses the whole `ReviewStatus` when its issue reads fail (no `gh`, no GitHub remote) even while pull request status is off, so the client then shows the refusal, not "PR status off"; answering `pull_requests: false` with bare rows there is a daemon change for M5 or a follow-up.
- M4c2: the issue's type comes from the daemon's default label mapping (`bug`→fix, `enhancement`→feat, `documentation`→docs, else feat) mirrored in the client; a user's own mapping in the daemon's settings is not sent to the web yet (M5 settings).
- M4b: review B ran from the orchestrator over M4a and M4b: CLEAN (also checked the round-3 fixes).
- M4b: review A round 3 fixes are not re-reviewed (round limit). A preselected location removed from the feed keeps the "waiting" note until the user picks another (pre-existing class, logged).
- M4b local checks (cloud, no mise): client lint, typecheck, jest 407 passed; Playwright mock (smoke, pseudo, screenshots) 20 passed and stack terminal+projects 8 passed, Chromium only. No Rust change.
- M4a+M4b: review B (conformance) ran from the orchestrator: CLEAN; it also checked the unreviewed review-A round-3 fixes (no new bug).
- M4b CI: web client jest worker ran out of memory (4 GB heap) on tests/projects/projects.test.tsx once; green on re-run, passes locally (11 tests, 20 s). Watch for recurrence; suspect the NewWorktreeDialog effect depending on the `project` object.
- Jest OOM (M4b watch-item above) resolved: recurred in M4c1 CI; root cause was StateIndicator's endless JS-driven pulse (Animated.loop) on the fixture's 12 working sessions, since projects.test.tsx alone did not stub reduced motion; each frame re-rendered outside act() and logged a stacked warning, retaining ~1.8 GB in one file (heap after gc 227 -> 1833 MB over 11 tests). tests/support/nativeSetup.js now defaults reduced motion on for the native Jest project (tests that check the pulse opt out by spy); same file stays at 97 -> 140 MB. Not the NewWorktreeDialog effect.
- M4a: `add_project` stores the path as typed (absolute required); a symlinked path to a known repository adds a second project (the daemon does not canonicalize). Desktop sent picker paths.
- M4a: `forget_project` stops the project's running sessions (daemon `ProjectRemove`, desktop behaviour); M4b's confirmation must say so (spec US2-4).
- M4a local checks (cloud, no mise/nextest): fmt, clippy -D warnings (workspace) clean; cargo test --workspace --no-fail-fast green except the pre-existing root/env failures (settings unreadable-file x3, leftover cleanup x2, signed commit, worktree unremovable path); ws_ orchestrator tests 60 passed after the r2 fixes; client lint, typecheck, jest 384; api-types --check current. Playwright not run (no UI change but the busy note). The full gate (nextest) is left to CI.
- M3e local checks (cloud, no mise/nextest): fmt, clippy -D warnings clean; cargo test --workspace --no-fail-fast green except the pre-existing root/env failures (settings unreadable-file x3, leftover cleanup x2, signed commit, worktree unremovable path); client lint, typecheck, jest 384. Playwright not run (stack e2e needs the EXPO_PUBLIC_E2E export; CI's job sets it).
- M3e T042a/T061 design: no new wire message. The daemon's log stream of a Primary, at PTY EOF, waits up to 3 s (RESPAWN_WAIT, about 12 supervision ticks; up to 60 s while the session is `Restarting`) for supervision to swap in a respawned primary and then continues on the new log from the old cursor, so the reader gets `TerminalLogReset` (relayed as `terminal_reset`) and the new output; no respawn → `TerminalLogEnded` as before (a final end is reported up to 3 s later). Shell instances are not supervised, so they end at once.
- M3e T062: a failed daemon conversation sets the relay's `ended` (input refused `session_ended`); no client "daemon lost" event is sent (the feed reports the daemon offline). Control channel bounded at 256; a full one closes the socket's terminal and refuses the input `busy` (no input dropped from the middle); the client stops taking input and keeps the busy note; showing the session again reopens it from `next`. The client closes a terminal's stream while its daemon is not online and resumes from `next` when it is back.
- M3e T063: the `.xterm` hook needs `EXPO_PUBLIC_E2E=1` at export: set in ci.yml (stack job) and mise `client-e2e-stack`; `scripts/local-stack.sh`'s own export (when MICOLD_LOCAL_WEB_DIR is unset) does not set it (out of bounds for this run), so a hand-run stack e2e against it needs the variable exported.
- M3e review A r3 F5 (nit): a terminal on a `needs-update` daemon shows "Connection lost"; a needs-update note like the transcript's would be exact.
- M3e review A F5 (pre-existing): `Terminals.transcripts` is still keyed by the raw session string; key it by SessionId as terminals now are.
- M3e: the web-view report (attention clears from the web) not done: needs a per-socket `WindowView` from the orchestrator; still open.
- M3d: the web client does not report what it has in view (daemon `WindowView`), so a session's `attention` (daemon `unread`) clears only when a desktop window reports it; the client hides the session open in its pane. Clearing it from the web needs the orchestrator to send a view report per socket (M5 or a follow-up).
- M3d: deferred M3c A r1 (card draft state lifted into TranscriptState) still not done: out of M3d's tasks; rare ordering, no answer lost.
- M3d local checks (cloud, no mise/nextest): fmt, clippy -D warnings clean; cargo test --workspace green except pre-existing root/env failures (settings unreadable-file, leftover cleanup, signed commit, worktree unremovable path); scripts/tests green except container-runtime and local-stack-kind (fail on main too); client lint, typecheck, jest 366; Playwright chromium (installed Chrome): mock 19 passed, stack structured.spec 4 passed incl. new US3-3 attention case. Firefox and WebKit left to CI.
- M3b: review B (conformance) not run: this unit has no Agent tool to dispatch a fresh reviewer; review A ran three rounds (code-review high, forked) and ended MINOR-ONLY. Run B on M3b's diff in the next unit if wanted.
- M3b done: M3a review B F1 (refusal of open_transcript/send_prompt for a daemon the viewer may not drive) and F2 (send_prompt to a terminal session refused `not_structured`) were already covered by ws_drive.rs and ws_structured.rs; F3 pointer added to specs/1732-client-ws-api/contracts/ws-protocol.md.
- M3b done: the client closes a transcript when its session leaves the feed (`remove`) or its daemon is no longer online (M3a review-A F2 note), RealOrchestratorApi.closeGoneTranscripts.
- M3b open (review A, pre-existing): terminal refusals still fold the error code into `reason` (`message.reason ?? message.code`), so a code-only terminal refusal shows the generic text; give `TerminalEvent.refused` `{code, reason?}` as transcripts now have (M3e).
- M3b open (review A nits): a transient transcript refusal (`timeout`, `daemon_unreachable`) on a healthy socket is retried only on reconnect or remount; a stream replaced by a second open of the same session on one socket shows "connection lost" until reconnect; early entries are tied to a relay only by seq continuity (a relay/open id in `transcript_entries` would make it exact).
- M3b: "Structured" is offered for `claude_code` only, by a client-side list (micold-core: only Claude Code has `structured_args`); a provider capability in `list_providers` would remove the list.
- M3b local checks (cloud, no mise/nextest): Rust untouched (cargo fmt --check clean); client lint, typecheck, protocol typecheck, jest 336 passed with coverage, bundle check; Playwright with the installed Chrome: mock suite 19 passed and real-stack suite 11 passed (incl. structured.spec.ts) in chromium. Firefox and WebKit left to CI.
- M3a review B minors for M3b: F1 refusal test for open_transcript/send_prompt by a non-driving viewer; F2 send_prompt to a terminal session refused (test or kind check in directory.rs prompt()); F3 pointer from specs/1732-client-ws-api/contracts/ws-protocol.md to structured-ws.md.

- M1b done: daemon-less kinds served only for the socket's `open_terminal`s (else `refused/terminal_not_open`).
- M1b done: the daemon sends no `SessionExited`; protocol 85 → 86 adds `DaemonMsg::TerminalLogEnded {exit_status}` at PTY EOF, relayed as `terminal_ended`. Still open (M2): reopen the log after a supervised restart of the primary (new epoch → `terminal_reset`).
- M1b: "Terminal" kind = `SessionCreate` (default provider) then `SessionKill` + `SessionOpenShell(1)` (R3); the stream and input address `Shell(1)` (first live shell, else Primary).
- M2 done (T042b): a session's relays share one input serial (`InProcess::input_serial`), taken and sent under one lock.
- M1b open: create/end/open await on the socket loop (create up to 30 s). `rename_session` served in M2 (T032).
- M1b local gate: fmt, clippy -D warnings clean; core tests and daemon lib/orchestrator/terminal_log green except root-only permission tests.
- Still open after M2 (review A F1, needs a client "daemon lost" event, not `terminal_ended`): terminal.rs:205 daemon conversation Err sets no `ended` and queues no `terminal_ended`.
- Still open after M2 (review A F2): ws.rs:497 `Terminals.open` keyed by the raw session string, not daemon + canonical SessionId.
- Still open after M2 (review A F3; a bounded channel would refuse input as `session_ended` when full): terminal.rs:207 unbounded control channel, no backpressure.

- M2: the stack e2e (T041) could not run in the cloud container (Playwright browser CDN blocked); CI's `client-e2e-stack` job is its first run.
- M2: T042a (reopen the primary's log after a supervised restart, `terminal_reset` to the client) NOT done: the relay sees only `TerminalLogEnded` at the old PTY's EOF and cannot tell a crash that will restart from a final end; it needs a daemon signal (lifecycle `Restarting`) or a bounded re-open retry, plus a real-daemon crash test the orchestrator suite lacks. Deferred to the next milestone (M3) by the orchestrator: the relay cannot tell a crash-restart from a final end. Needs a fresh unit (design + test harness); input lanes already key by epoch.
- M2 T042: pseudo.spec covers the rename dialog and the terminal view; the disconnected and ended states are not reachable with the mock API in the pseudo run (ended sessions leave the list) and are covered by jest (TerminalView.test.tsx, en+pl).
- US1 split into M1a, M1b, M1c and M2 (milestones.md rule 3: each about 800 lines or fewer); epic milestones stay M3-M5.
- Plan and tasks written by one unit without reviews (no Agent tool): plan review and tasks review still owed, then speckit-analyze and checklist closing.
- Plan decision: daemon raw output log (4 MiB ring, byte offsets) instead of grid frames, research R1; rename reuses WorktreeRename (R7); T001 (M1a) confirms shell-primary create (R3).


- M4a CI red (diff coverage 78.9%): added default-refusal test for M4a LinkDirectory methods.
- M4c2 review B: CLEAN (3 nits; T078 wording fixed; dialog keeps issue name when switching back to New branch, logged).
- M5e5 review B round 1: CHANGES F1-F3 fixed; F4 red waiver accepted (M5e3 precedent)
- M5f1 review A round-3 fixes (editor state in `ChangesView`, read-only editor while a write runs, a draft editor closed once sent) not re-reviewed (round limit); covered by jest tests that failed before them.
