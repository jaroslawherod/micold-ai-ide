# TDD cycle log — #2061

## M1b (T012–T016)

| Task | Behaviour | Red | Green |
|---|---|---|---|
| T012 | `ws_session_control.rs`: list_providers, create (terminal, provider), end, end twice, refusals | **Not run.** Written in the same unit as T013 and landed in one commit (94fc07d); no failing run was captured. | `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_session_control` green at 94fc07d |
| T014 | `ws_terminal.rs`: replay then live with contiguous `pos`, `from` resume, `terminal_gap`, `terminal_reset`, input/resize, `terminal_ended` | **Not run.** Same as T012: one commit with T015, no red evidence. | `... --test orchestrator ws_terminal` green at 94fc07d |
| T015 | 1 MiB backlog cap → `terminal_gap` | Not run. | unit test in `orchestrator/terminal.rs` green |
| — | `ExitOutcome::code` | Not run. | `supervision.rs` unit test green |

Honest record: M1b did not follow red-then-green for these tasks; the tests were written beside the
implementation. Before each was committed it was checked to assert the behaviour (not a tautology) by
reading it against contracts/terminal-ws.md, not by a failing run. From M1c on, red runs are logged here
before the green commit.

## M1c red runs

| Task | Test | Red evidence (before the green commit) |
|---|---|---|
| T018 | tests/terminal/stream.test.ts | `Cannot find module '../../src/features/terminal/stream'` |
| T020 | packages/protocol/tests/real/terminal.test.ts, mockTerminal.test.ts | `listProviders is not a function`; `Cannot find module '../../src/terminalBytes'` (4 failed) |
| T022 | tests/i18n/refusal-reasons.test.ts | `refusalMessage is not a function` |
| T024 | tests/session/NewSessionDialog.test.tsx, EndSessionDialog.test.tsx | `Cannot find module …/NewSessionDialog`, `…/EndSessionDialog` |
| T026 | tests/session/TerminalView.test.tsx, TerminalView.native.test.tsx | `Cannot find module …/TerminalView` |
| T028 | e2e/pseudo.spec.ts (chromium, local Chrome) | `getByTestId('terminal-view')` not visible after Start: SessionContent does not show the terminal. e2e/stack/terminal.spec.ts not run locally (no daemon build / browsers in the cloud sandbox); CI runs it |

## M2 (T031–T042b)

Each red test landed in its own commit before the green commit; the failing run's output was not
saved by the unit, so the red evidence is the commit pair (check out the red commit and run the
named test to reproduce the failure).

| Tasks | Test | Red commit | Green commit | Green run |
|---|---|---|---|---|
| T031/T032 | `ws_session_control.rs` rename sets and clears display name | fb52f58 | adaf4a6 | `cargo test -p micold-daemon --test orchestrator ws_session_control` |
| T033/T034 | `tests/session/RenameDialog.test.tsx`, label precedence | 74f9089 | 553e5ac | `npx jest tests/session` |
| T035/T036 | `tests/session/TerminalView.test.tsx` paste | d521906 | 6b9e704 | `npx jest tests/session/TerminalView.test.tsx` |
| T037/T038 | `tests/session/Switching.test.tsx` | 2e9d697 | a814c5a | `npx jest tests/session` |
| T039/T040 | `tests/session/TerminalView.test.tsx` lost connection | d9b68cb | 185e003 | `npx jest tests/session` |
| T042b | `ws_terminal.rs` two sockets share one serial | ea38544 | c1871f6 | `cargo test -p micold-daemon --test orchestrator ws_terminal` |
| review A F2 | `pasteBytes` strips paste markers | written with the fix (not run red) | 8e97990 | `npx jest tests/session/TerminalView.test.tsx` (13 passed) |
| review A r2 F1 | `pasteBytes` strips nested markers (no ESC/CSI survives) | red run before the fix: `Expected "…a[201~b201~…" Received "…a[20[201~1~b201~…"` with the ESC still present (1 failed, 13 passed) | this commit | `npx jest tests` (300 passed) |

## M3a (T046–T050)

| Tasks | Test | Red evidence | Green run |
|---|---|---|---|
| T046/T047 | `read_structured_events.rs` `a_follow_read_pushes_later_events_live` | commit eb3fab6: `error[E0559]: variant ClientMsg::ReadStructuredEvents has no field named follow` | `cargo test -p micold-daemon --test orchestrator read_structured_events` (5 passed) |
| T048 | `client_api::messages` `the_structured_contract_round_trips` | run before the types: `panicked at messages.rs:768` (unknown variant `open_transcript`; 1 failed, 36 passed) | `cargo test -p micold-core --lib client_api` |
| T049/T050 | `orchestrator/ws_structured.rs` (2 tests) | test committed before the relay (the server answers `unknown_type` for `open_transcript`/`send_prompt`; not run red, the JSON test compiles against either tree) | `cargo test -p micold-daemon --test orchestrator ws_structured` (2 passed) |
| T050 | `transcript::tests::entries_are_numbered_on_and_a_resent_snapshot_is_refused` | written with the relay | lib test |

## M3b (T051–T054)

| Tasks | Test | Red evidence | Green run |
|---|---|---|---|
| T051 | `apps/client/tests/transcript/stream.test.ts` (7) | e889066: `Cannot find module '../../src/features/transcript/stream'` | f776a56, `jest --testPathPatterns transcript` (7 passed) |
| T052 | `packages/protocol/tests/real/transcript.test.ts` (9) | c1ea525: `TypeError: c.api.openTranscript is not a function` (9 failed) | 143090e, `jest --testPathPatterns protocol/tests/real` (42 passed) |
| T052 | `apps/client/tests/transcript/TranscriptView.test.tsx` (10) | 9ac54ec: module missing (not run red separately) | 43f95cd (10 passed) |
| T053 | `NewSessionDialog.test.tsx` Structured choice (2), `SessionContent.test.tsx` transcript (1) | 99cff5c: 3 failed, 6 passed | 945d7df, full client jest 325 passed |
| T054 | `e2e/stack/structured.spec.ts`, `e2e/pseudo.spec.ts` structured walk | e2e (no red phase) | local Chrome: stack suite 11 passed (chromium), mock suite 19 passed (chromium) |

## M3d (T058-T060)

| Tasks | Behaviour | Red | Green |
|---|---|---|---|
| T058 | attention list, flag, notifications (US3-3) | **Not run.** Tests and implementation landed together in 85f8d81; no failing run was captured. | client jest; `e2e/stack/structured.spec.ts` (4 passed incl. US3-3 attention case) |
| T059 | usage in the transcript header, subagent rows | **Not run.** Same commit 85f8d81. | `tests/transcript` (jest) |
| T060 | prompt pictures: pick or drop, limits, refusals, `images` on send | **Not run.** Same commit 85f8d81. | `tests/transcript/attachments.test.tsx`; Rust `cargo test -p micold-core attach` (`client_api::attach`, `structured::attachment`) |

Honest record: as in M1b, red was not run separately for M3d; the tests were written beside the
implementation. Green evidence at 85f8d81: client jest 366 passed, stack structured.spec 4 passed
(incl. US3-3), Rust attach tests green. Review follow-up (this commit): `oversized_data_is_refused_before_decoding`
asserts the "at most" refusal for data over the base64 bound; before the check the same input
fails earlier as "not base64" (no "at most"), so the test cannot pass without it. Added client tests
for `platform/files`, `platform/notify` and picture removal to meet the web diff-coverage gate
(client jest 375 passed).

## M4a (projects and worktrees backend)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T064 | contracts/projects-ws.md round-trips; `Location.status`; classify | `cargo test -p micold-core --lib the_projects_contract`: did not compile, `no field status on Location`, `cannot find type LocationStatus` (before 9c3bdc80d) | 50 client_api tests passed (9c3bdc80d) |
| T065/T066 | add, refuse a plain folder, forget (folder stays), branches with `blocked`, worktree from new and existing branch, refusals | `cargo test -p micold-daemon --test orchestrator ws_projects` at 9c3bdc80d: both tests failed (`unsupported` from the trait defaults, ws_projects.rs:48, :86) | both passed after the `InProcess` implementation |
| T067 | terminal `busy` note wording | test text changed with the string (TerminalView.test.tsx); no separate red run | jest 74 passed (TerminalView, i18n) |

## M4b (projects and worktrees in the web client)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T068 | real and mock `addProject`, `forgetProject`, `listBranches`, `createWorktree` (70 s / 310 s deadlines), `Location.status` | tests written with the code, no separate red run recorded; the long-deadline test first failed on the ping deadline (socket closed at 40 s silence), fixed in the test | protocol jest 115 passed |
| T069/T070 | Add project, Forget (sessions stop, files stay), New worktree (new, existing by typeahead, blocked disabled) then New session in it, status glyph; en+pl; refusal keys | written with the code; review A fixes each added a test that failed before its fix (waiting for a preselected worktree, picked daemon gone, location gone, branch unpicked) | client jest 407 passed |
| T071 | stack e2e add, create, start, forget; pseudo-locale dialogs; user guide | first stack run failed on `aria-checked` (not rendered by RN web), asserts the checked glyph instead | stack projects.spec.ts passed (Chromium) |

## M4c1 (GitHub issues and PR/CI status backend)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T073 | `IssueList`/`ReviewStatus` and `Issues`/`ReviewStatus` results round-trip; protocol 87 to 88; schema hash | written with the code in f630c4f; no separate red run recorded | `protocol_roundtrip` and `schema_hash` tests passed (f630c4f) |
| T074 | daemon answers with its own `gh` (injected `GithubSource`); refusals (`github_disabled`, `no_github_remote`, `gh_missing`, `not_signed_in`, ...); PR-off cases | written with the code in f630c4f (`ws_github.rs`); no separate red run recorded. Review A fixes each added a test written with its fix (e9044b3 PR-off refusal and bounded issue reads, c0a28a3 12 s budget and flags, 0665a50 all-failing issue reads); no separate red run recorded | `cargo test -p micold-daemon --test orchestrator ws_github` passed after each of f630c4f, e9044b3, c0a28a3, 0665a50 |
| T075 | orchestrator relays `list_issues` (optional `search`) and `review_status`; request classification (read access) | written with the code in f630c4f; no separate red run recorded | orchestrator tests passed (f630c4f) |

## M5c (settings relay)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T092 | design pass | n/a (docs) | n/a |
| T093 | settings contract round-trips; `get_settings` Read, `update_settings` Write | `the_settings_contract_round_trips` failed before the types (unknown variant) | core `client_api` 52 passed |
| T094 | ws_settings: read, change only named, second client sees it; foreign refused and unchanged; unknown `not_found` | written before the relay but first run after it: no red run recorded; review fixes (unchanged check, `not_found`) added with no separate red run | `ws_settings` passed |
| T095 | relay in directory.rs / ws.rs / list.rs; empty change sends no `SettingsSet` | covered by T094 | orchestrator `ws_` passed |

## M5d2 (GitHub token)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T104 | design pass | n/a (docs) | n/a |
| T105 | contract round-trips (`get_github_tokens`, `set_github_tokens`, `set_github_token`, `github_tokens`); classify; protocol 93 | written with the types: no separate red run recorded | core `client_api` and `protocol_roundtrip`, `schema_hash` passed |
| T106 | `ws_settings`: state, opt-in, save (mode 0600) and remove, blank and spaced token `invalid_token`, foreign `not_permitted`, unknown `not_found`; token in no reply, no log, no refusal | written with the relay: no separate red run recorded; mutation check after the gate (see below) | `cargo test -p micold-daemon --test orchestrator ws_settings` 8 passed |
| T107 | stored token answers git only while the opt-in is on; session git env carries the github.com helper only then; add-by-URL helper reads the file and keeps the token out of argv | written with the code: no separate red run recorded; mutation check after the gate (see below) | `cargo test -p micold-daemon --lib stored` 3 passed |
| T108 | real and mock API; dialog block: opt-in, save, remove, refusal, load failure; en + pl; axe and pseudo e2e | written with the code: no separate red run recorded | protocol and client jest passed; Playwright chromium smoke and pseudo 17 passed |


## M5e2 (review comments web relay)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T113 | `get_review`/`edit_review`/`review` contract round-trips; `classify` Read/Write; schema and TS types regenerated | written with the types: no separate red run recorded | core `client_api` tests passed; `scripts/api-types.sh --check` clean |
| T114 | `ws_review`: each edit kind and read back, foreign `not_permitted`, unknown `not_found`, refusals carry the daemon's reason and change nothing | written with the relay: no separate red run recorded | `ws_review` passed |
| T114 (review fix) | a Sent comment reads `sent`; mark `applied` and `answered` (with note) read back with status and reply; a reported comment is refused a second mark; `pr: 0` refused `invalid_input` | not possible for the Sent/mark reads: the arms existed, so the new `ws_review` test passes against the code it covers (coverage added, not behaviour); `pr: 0` and read-after-edit failure fixes written with the fix, no separate red run | `cargo test -p micold-daemon --test orchestrator ws_review` 4 passed; `--lib review_relay` 2 passed |
| T115 | real `getReview`/`editReview` map wire to `ReviewEntry`; `edit_review` waits the 70 s `ADD_PROJECT_TIMEOUT_MS` (it opens a conversation, stores, reads back) | mapping written with the code: no separate red run recorded; the timeout change has no test (a fake-timer test would restate the constant) | protocol jest passed |
| T115 (review fix) | mock follows the daemon: set_text/delete on a non-draft and mark on anything but Sent are `refused`; add needs `quote.length == end-start+1`; `pr: 0` is `invalid_input`; `control.markReviewSent` stands in for a send | ran `mockProjects.test.ts` against the old mock arm plus the control: 2 failed (the refusal reasons, the Sent flow) | with the fix: protocol jest 157 passed |

## M5e3 (reviewed marks and send, web relay)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T117 | `ChangeIds` round-trips (protocol 95); `change_ids_at` covers every changed file sorted, an id moves when its file changes, the root lists its uncommitted files | written with the code: no separate red run recorded; the version pin test failed at 94 before its bump | `cargo test -p micold-daemon --lib change_reads` 27 passed; core `protocol_roundtrip`, `schema_hash` passed |
| T118 | `set_reviewed`, `send_review`, `review.marks` round-trip; both Write | written with the types: no separate red run recorded; the schema test failed stale until `scripts/api-types.sh` | core `client_api` tests passed |
| T119 | `ws_review`: mark current, stale after the file changes, unmark; unchanged file `not_changed`; bad path `invalid_input`; send without a session refused and drafts kept | written with the relay: no separate red run recorded | `cargo test -p micold-daemon --test orchestrator ws_review` 6 passed |
| T120 | real `setReviewed`/`sendReview` and marks decoding; mock marks and send | written with the code: typecheck failed on the api stub until marks were added | protocol jest 24 passed (review, mockProjects) |

M5e3 red-run waiver (review B round 1 F2): T117–T120 were written with their code, so no failing run was recorded before the code. A red run now would only restate the obvious (removing the new message variants or methods breaks the build, not an assertion). Two failures were seen in the run: `protocol_roundtrip::the_protocol_version_is_the_one_the_schema_hash_pins` (left 95, right 94) and `client_api_schema::the_checked_in_schema_equals_the_generated_one` (stale schema), plus a TS typecheck failure on the `api.test.ts` stub missing `marks`. Behaviour tests (`ws_review` stale mark, `not_changed`, refused send) were not seen red: waived, coverage added with the code.


### M5e3 review A round 1 fixes

| Fix | Behavior | Red | Green |
|---|---|---|---|
| F1 | `.git` removed after a mark: `get_review` still returns the comments, the mark without `current` | old code: `a_failed_change_read_leaves_the_review_readable_with_marks_unknown` failed at ws_review.rs:452, `{"code":"refused","id":3,"message":"not a git repository"}` left "error" right "review" | `cargo test -p micold-daemon --test orchestrator ws_review` 7 passed |
| F2 | `set_reviewed` `../x` with `reviewed: true` refused `invalid_input` before the git read | old code: ws_review.rs:395 left "not_changed" right "invalid_input" (`../x has no change to mark`) | same run, 7 passed |
| F3 | mock `setReviewed` refuses `../x`, `/abs`, `""`, `a//b` as `invalid_input` for both values | old mock: mockProjects.test.ts "Received promise resolved instead of rejected", 1 failed 158 passed | protocol jest 159 passed |

## M5e4 (a pull request's files, daemon read)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T122 | `PrChanges` round-trips (protocol 96) | the roundtrip entries and the 96 pins were written first; `protocol_roundtrip::the_protocol_version_is_the_one_the_schema_hash_pins` failed (left 96 pin vs 95) until it and `PROTOCOL_VERSION` agreed | `cargo test -p micold-core --test main protocol_roundtrip schema_hash routed_codec` passed |
| T123 | `pr_changes_from`: files sorted by path with ids, `pr_too_large` on 406, a reading failure's code; `github_disabled` while pull request status is off | the three `pr_changes_from` tests were written before the function: the build failed (no `pr_changes_from`, no `OperationResult::PrChanges`), a compile red, not an assertion red; the `github_disabled` test (review B F4) was added after the code and not seen red: waived | `cargo test -p micold-daemon --lib github_reads` 4 passed |

## M5e5 (a pull request's files and marks, web relay)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T125 | `list_pr_changes`, `pr_change_list`, `set_reviewed` with `pr` round-trip; `list_pr_changes` Read | written with the types: no separate red run recorded; the schema test is stale until `scripts/api-types.sh` | `cargo test -p micold-core --lib client_api` 53 passed |
| T126 | `ws_review_pr`: file list, `pr_too_large`, `invalid_input` for 0, `not_found`, `github_disabled`; mark current, stale after the pull request changes, unknown when unreadable; `not_changed`; unmark reads no diff | the mark test failed first on the fixture (`the project root has no pull request to mark files of`), fixed by marking on a worktree; the behaviour assertions were written with the relay and not seen red: waived as M5e3's | `cargo test -p micold-daemon --test orchestrator ws_review` 9 passed |
| T127 | real `listPrChanges` and `setReviewed(pr)`; mock pull request files, marks per pull request, root and 0 refused | mock test failed first (`refused` `not_changed` on the project root's files), then the root refusal was added | protocol jest 161 passed |

### M5e5 review A fixes

| Fix | Behavior | Red | Green |
|---|---|---|---|
| r1 F3 | a pull request's mark past the daemon's cap is unknown, not stale; marking it is `not_listed` | written with the fix (unit `a_pull_requests_mark_is_unknown_past_the_listed_files`): not seen red | `cargo test -p micold-daemon --lib review_relay` 3 passed |
| r1 F4 | a pull request mark on the project root refused `invalid_input` before any diff read | written with the fix: not seen red | `ws_review` 9 passed |
| r2 F1 | a refused pull request read does not stop the next one's | with the old `break`: ws_review_pr.rs:220 marks `[{a.rs,30},{b.txt,31}]` without `current` | `ws_review` 10 passed |
| r2 F3 | `not_changed`, `not_listed`, `pr_too_large` have en and pl text | — | client jest i18n + protocol 250 passed |

### M5e6a

| Task | Behavior | Red | Green |
|---|---|---|---|
| T129 | `PrHead`, `PrFileDiff` and their answers round-trip; protocol 97 | `cargo test -p micold-core --test main protocol_roundtrip`: `no variant named PrHead/PrFileDiff` (E0599) | 78 passed (`protocol_roundtrip`, `schema_hash`) |
| T130 | head from the branch's list; `pr_not_found` (no diff read); `not_in_pr`; `pr_too_large`; text and binary diff with the head; `github_disabled` | written with the code; the diff test failed first on its fixture (the fake answers one `diff` per script entry), not seen red on behaviour | `cargo test -p micold-daemon --lib github_reads` 10 passed |

### M5e6a review A fixes

| Fix | Behavior | Red | Green |
|---|---|---|---|
| r1 F1 | a push between the head and diff reads is refused `pr_moved` | written with the fix: not seen red | `github_reads` 13 passed |
| r1 F2 | a `large` file is `TooLarge` unless `force_large`; over the wire budget `diff_too_large` | written with the fix: not seen red | same run |
| r1 F3 | an unknown worktree is `not_found` | written with the fix: not seen red | same run |

### M5e6b

| Task | Behavior | Red | Green |
|---|---|---|---|
| T131 | `pr_file_diff`, its answer, `add` with `pr`, `send_review` with `pr` round-trip; `pr_file_diff` is a read | written with the types (a round-trip needs them): not seen red (see the M5e6b red-run waiver) | `cargo test -p micold-core --lib client_api` 53 passed; `api-types.sh --check` current |
| T132 | diff with head; `pr_not_found`, `not_in_pr`, `pr_moved`, `invalid_input` (0, root), `not_found`; anchored comment; bad anchor refused; send reads `PrHead` first | not seen red before the code; red run after the fact: with `directory.rs`, `ws.rs`, `review_relay.rs` reverted to the M5e6a version, `cargo test -p micold-daemon --test orchestrator ws_review_pr` does not compile (`E0027: pattern does not mention field pr` in `review_relay.rs`; see the waiver). The diff test failed first on its fixture (line continuations strip the context line's space) | `cargo test -p micold-daemon --test orchestrator ws_review` 13 passed |
| T133 | real and mock `prFileDiff`, `editReview` anchor, `sendReview` with `pr`; en and pl refusal text | red run after the fact: with `RealOrchestratorApi.ts` reverted to the M5e6a version, `jest packages/protocol/tests/real/review.test.ts` fails: `TypeError: api.prFileDiff is not a function` (1 failed, 162 passed); restored, 163 passed | client jest 599 passed, lint and typecheck clean |

M5e6b red-run waiver (review round 1): T131 and T132 were written with their code. T131 is a round-trip over new message variants: without the types the test does not compile (E0599), so no assertion can fail. T132 was run against `directory.rs`, `ws.rs` and `review_relay.rs` reverted to M5e6a: the daemon crate fails to build (E0027 on `ReviewEdit::Add` missing `pr`, because the core types stay), so the contract tests cannot run red on behaviour; the new refusal reasons (`pr_not_found`, `not_in_pr`, `pr_moved`, `invalid_input`) have no code path before the change. T133 has a real red run (above) for `prFileDiff`; the mock and i18n tests were not seen red and are waived on the same ground as M5e3's.

### M5f1

| Task | Behavior | Red | Green |
|---|---|---|---|
| T135 | `useReview`: read on open, writes replace the entry, a refused write keeps it with its reason, one write at a time, a left location's answer dropped, Refresh re-reads | `jest tests/review/useReview`: suite failed, `Cannot find module '../../src/features/review/useReview'` | 9 passed |
| T136 | rows say "reviewed" / "changed since review"; "n of m files reviewed"; mark, mark again, unmark; a pull request's mark ignored; `not_changed` in words; pl | `jest tests/changes/Review* tests/changes/LineComments`: 19 of 20 failed, `Unable to find an element with testID: review-progress` / `review-mark` (the pull request's-mark test passed vacuously) | 5 passed |
| T137 | comment button per line, `add` on the new or old side with its quote, blank not saved, Cancel, edit and delete a draft, a sent comment's status and reply, off-diff comments listed, other files and pull requests left out; pl | same red run: `Unable to find an element with testID: diff-comment-line` (by label "Comment on new line 2") | 7 passed |
| T138 | send bar: no drafts off, count, send, clear sent, a pull request's drafts not counted, sending state, refused send and failed read in words, Refresh re-reads; pl; mock e2e (comment, mark, send) | same red run: `review-drafts` / `review-send` not found | 8 passed; Playwright chromium `changes.spec.ts` "review a worktree" passed |

| Fix | Behavior | Red | Green |
|---|---|---|---|
| A r1 F2 | saving one line's comment closes only that line's editor | with `apps/client/src` stashed to 3fe2361: failed (the line-1 editor closed) | passed |
| A r1 F3 | a Refresh keeps the open diff, and the editor under it, until the re-read answers | same stash: failed (`comment-input` gone while the re-read ran) | passed |
| A r1 F4 | a Refresh during a write reads once the write answers | same stash: failed (1 read, not 2) | passed |
| A r1 F5 | the entry is read again every 2 s while `sending` | same stash: failed | passed |
| A r1 F6 | a location change forgets the running write | same stash: failed (`busy` stayed true) | passed |
| A r1 F7 | a mark the file changed since can be removed | same stash: failed (no `review-unmark`) | passed |
| A r1 F8 | the count uses the list's `total`, and is hidden until the list is read | same stash: failed | passed |
| A r1 F9 | a comment whose line no longer reads as quoted is listed off the diff | same stash: failed | passed |
| A r1 F1 | the comment card's screen-reader label wraps the text only, not Edit and Delete (native) | not testable in jest's host tree (no screen reader): not seen red | — |
| A r2 F1 | a new comment's editor keeps its text when a Refresh moves its line (listed off the diff) and saves on the line it was opened on | with `apps/client/src` stashed to 8784725: failed | passed |
| A r2 F2 | a slow read is not replaced by each sending-poll tick | same stash: failed (`sending` stayed true) | passed |
| A r2 F3 | a draft's edit keeps its text when a re-read moves the comment off the diff | same stash: failed | passed |
| A r2 F4 | a CRLF quote matches its line (`\r` stripped, as `anchor::bare`) | same stash: failed | passed |
| A r2 F6 | the count includes current marks on files past the listed ones, up to `total` | same stash: failed | passed |
| A r2 F7 | Show anyway shows the diff loading again (only a Refresh keeps the open diff) | same stash: failed | passed |
| A r2 F5 | the location reset runs on a location change only, not on a new `orchestrator` | not testable (the provider's api is fixed for its life): not seen red | — |
| A r3 F3, F4 | the open comment editor lives in `ChangesView` per file, so Show anyway (or the same row pressed again) keeps its text | with `apps/client/src` stashed to 169373a: failed | passed |
| A r3 F6 | a draft's editor closes once a re-read shows the comment sent | same stash: failed | passed |
| A r3 F5 | the editor is read-only while a write runs, so no text typed after Save is lost | covered by "closes only the editor whose comment was saved" (typing waits for the save) | passed |

## M5f2 (T139–T142): a pull request in the Changes view

Red at 09e63e39c (tests committed before the code): 13 of 14 failed, each for the missing switch
(`Unable to find an element with testID: changes-source-pr`) or `changesErrorKey` lacking the pull
request wording; the one that passed is "offers no switch where the location has no pull request".

| Task | Behaviour | Red | Green |
|---|---|---|---|
| T139 | the list from `listPrChanges`, a file's diff from `prFileDiff` (not `fileDiff`) with its head | failed (no switch) | passed |
| T139 | switching back starts the working tree afresh; the pull request's late answer is dropped | failed | passed |
| T139 | `github_disabled` on a pull request read says pull request status is off; `pr_moved` asks for a reload | failed | passed |
| T140 | the switch shows only with a pull request on the location's row, and falls back once the row has none | failed | passed |
| T140 | the header names the pull request and the head commit its diff was read at; Polish | failed | passed |
| T141 | `add` anchored on the diff's head; only the pull request's comments, drafts and marks counted | failed | passed |
| T141 | `setReviewed`, `sendReview` and `clear_sent` carry `pr` | failed | passed |
| T142 | mock e2e `review a pull request` (chromium, Chrome channel) | written after the code | passed |
| A r1 F1 | a Refresh keeps the pull request, its open file and comment editor, even while the status re-read fails | with `apps/client/src` stashed to 0369c86a0: failed | passed |
| A r1 F2 | a comment editor does not carry from the working tree to the pull request's same file | same stash: failed | passed |
| A r1 F3 | a comment is anchored on the head its line was read at, after a Refresh read a later head | same stash: failed | passed |
| A r1 F5 | a refusal is dropped when the source changes | same stash: failed | passed |
| A r1 F4 | a pull request comment with no head says why (`review.comment.noHead`) | not reachable from the UI once F3 holds the head: not seen red | — |
| A r2 F1 | a write's refusal is not shown once the source changed while it ran | with `useReview.ts` stashed to 489b4c26c: failed (`refusal.busy` shown) | passed |
| A r2 F3 | a comment editor opened again after a Refresh read a later head anchors on that head | with `ChangesView.tsx` stashed to 489b4c26c: failed (anchored on the old head) | passed |
| A r2 F4 | a pull request `add` without an anchor writes nothing and says why | passed on 489b4c26c too (the behaviour was there, untested) | passed |
| A r2 F2, F5 | a stale editor update after leaving the source changes nothing; the editor is keyed by location too | see B r1 F1 below | — |
| A r3 | nits only: the source recorded at commit, `review.comment.noHead` worded for both causes, the probe fixture reused | refactor, green throughout | passed |
| B r1 F1 | a save that answers after the user left its source leaves the other source's editor open | with `ChangesView.tsx` at 489b4c26c: failed (the editor closed) | passed |
| B r1 F1 | a comment editor does not carry to another location's same file | same: failed (the editor showed) | passed |
| B r1 F2 | a row whose pull request is another number goes back to the working tree | passed at 489b4c26c too (covered behaviour, untested) | passed |
| T143 | design pass (plan.md *M5f3 design*) | not a behaviour | — |
| T144 | `useReview` `mark`, `discardPending`, ranged `add`; Shift+click range (`extendTo`) | written with the code, then run: green (red not observed for this first cut, stated honestly) | passed |
| T145 | the drawer and its Open / hand marks / discard in `ChangesView` | written with the code, green (red not observed for the first cut) | passed |
| T146 | en + pl; mock e2e `the review drawer and hand marks` (chromium, `PW_CHROMIUM_CHANNEL=chrome`) | written after the code | passed |
| A r1 F1 | Open works while the other source's list has failed | with `apps/client/src` stashed to fc3eb4872: failed | passed |
| A r1 F2 | the answer note closes once the comment is not sent | same stash: failed | passed |
| A r1 F3 | a range is quoted as the diff reads at Save | same stash: failed | passed |
| A r1 F4 | a pending Open is dropped on a manual source switch | passed at fc3eb4872 too in the mock (its list resolves in order); the fix is by construction | passed |
| A r1 F6 | the discard question stays open when refused, with the reason | same stash: failed | passed |
| T148 | `report_view` marks an unread session read; half, unknown, not-a-session reports refused; empty report ok (`ws_view.rs`) | red first: `unknown_type` (request not yet known), before the request, `LinkDirectory::report_view` and `ViewHandle` | passed |
| T149 | `reportView` on the real API (`transcript.test.ts`) | with `RealOrchestratorApi.ts` at origin/main: failed (`api.reportView is not a function`) | passed |
| T150 | `useViewReport` reports while focused, online and connected; withdraws on unmount (`viewReport.test.tsx`) | with `useViewReport.ts` removed: failed (`Cannot find module`) | passed |
| A r1 F1 | a view relay is no notice or reveal target, and counts as in view while it lasts (`attention.rs` unit tests) | red first: `Views::set_relay_view` did not exist (does not compile); the relay of the first cut was in `focus_order` by construction | passed |
| A r1 F2 | a withdrawn report or closed socket stops counting as in view | same unit test (`remove`, unfocused report) | passed |
| T152 | `openLink` opens http(s) with `noopener,noreferrer`, nothing else (`openLink.test.ts`); `TerminalView` loads `WebLinksAddon(openLink)` (`TerminalView.test.tsx`) | red first: `Cannot find module '../../src/platform/openLink'` | passed |
| T153 | two panes: offered only with another terminal session, both live with the route's active, focus-in opens the other, One pane, another session alone and the pair back, Polish (`Switching.test.tsx`) | red first: `Unable to find an element with testID: terminal-split-open` | passed |
| T153 | the pair survives the content pane mounting anew | with the pair in `useState`: failed (found by the mock e2e: each `router.push` mounts the page anew) | passed |
| T154 | mock e2e `terminal.spec.ts`: a typed URL opens through `window.open(url, "_blank", "noopener,noreferrer")`; two panes, a click into the other opens it, Back keeps both, One pane (chromium via Chrome channel) | written after the code; the second test failed first on the remount above | passed |
| M5g2 A r1 | `Switching.test.tsx`: a focus alone opens nothing, a press or a key does; Back from the pressed pane blurs it; no side by side when narrow. e2e `terminal.spec.ts`: the link opens a real popup whose `window.opener` is null (B r1 F2); after Back no `.xterm` holds focus | written with the fix | passed (jest 74 in session+terminal; mock e2e chromium 5 with navigation.spec.ts) |
| T156 | `Registry::forget` (refused while online/linking, closes a silent link), `Registry::reset` (`registry.rs` unit tests) | written with the code in one commit; red not observed live. Checked after: the tests name `forget`/`reset`, absent on origin/main, so they do not compile there | passed |
| T157 | three client API requests round-trip; `ws_daemons.rs`: details carry kind, version, last seen, capabilities; an online daemon is refused `daemon_online`; reconnect ends the link and the daemon dials again; an offline daemon is forgotten and leaves both lists | written with the code; against origin/main the requests are unknown (`unknown_type`) and `Hub::reset_link`, `Registry::forget` do not exist (no compile) | passed |
| T158 | `listDaemonDetails`, `forgetDaemon`, `reconnectDaemon` on the real API (`daemons.test.ts`) | with `packages/protocol/src` at 37be0222e: failed (3 of 3) | passed |
| T159 | Daemons section: rows, Forget only when offline, refusal shown, Reconnect then back online (`daemons.test.tsx`) | with `apps/client/src` and `packages/protocol/src` at 37be0222e: failed (`Unable to find an element with testID: daemon-row-d1`) | passed |
| T160 | en + pl strings; mock e2e `daemons.spec.ts` | written after the code | passed |
| M5g3a A r1 F1 | mock refuses `daemon_online` only for an online daemon and always reports `lastSeen`, as the real registry does | not asserted separately (mock parity fix) | passed |
| M5g3a A r1 F2 | reconnect of an offline daemon whose link ended is `ok` (`an_offline_daemon_is_forgotten_and_leaves_the_list`: the daemon is dropped, no silent link kept) | the earlier test kept a registered silent link, so the no-op path was not reached | passed |
| T201 | env-include fields read and saved by `update_settings`, timeout clamped, a second client sees it (`ws_settings::the_environment_include_settings_are_read_and_saved`); `client_api` round trip | before `messages.rs`/`directory.rs` changes: failed (`assertion left: Null, right: true` at `ws_settings.rs:63`) | passed |
| T202 | real client sends and reads the three fields; mock clamps the timeout (`settings.test.ts`, `mockProjects.test.ts`) | written with the code; only typecheck was red before it (`Property 'env_include_enabled' does not exist on type 'Settings'`); red test run not observed | passed |
| T203 | Environment include group: values, save together, clamped timeout shown, invalid timeout not sent, refusal shown (`envInclude.test.tsx`) | written with the component, after the code (as T160); red not observed | passed |
| M6a1 A r1 F1 | a disabled include saves with an invalid timeout, sending the last valid one (`envInclude.test.tsx`) | written with the fix; red not observed | passed |
| T204 | en + pl strings; user guide *Settings*; contract M6a1 | docs, no test | i18n key parity test passed |

| T231 | `paletteQuery`, `narrow`, `terminalOnlyOf`, the fallback list (`commands.test.ts`) | red first: `Cannot find module '../../src/features/transcript/commands'` | passed |
| T232 | palette in the composer: open and narrow, empty note, arrows and wrap, Enter/Tab/press accept, Escape, terminal-only row fills nothing, terminal-only draft refused, other slash text sent, Polish (`commandPalette.test.tsx`) | red first: 7 of 7 failed (`Unable to find an element with testID: command-row-...`), before `Composer.tsx` held the palette | passed |
| T233 | large editor: copy, Done, Cancel, Ctrl/Cmd+Enter, Escape, pictures kept, disabled, Polish (`largeEditor.test.tsx`) | red first: 6 of 6 failed (`Unable to find an element with testID: composer-expand`) | passed |
| M6b A r1 F1 | `commands.none` says Ctrl+Enter or Cmd+Enter sends (en + pl, asserted in `commandPalette.test.tsx`) | written with the fix | passed |
| M6b A r1 F2 | Enter/Tab/press on a terminal-only row shows the refusal alert and fills nothing (`commandPalette.test.tsx`) | written with the fix; not run red separately | passed |
| M6b A r1 F3 | Enter on an open palette is consumed and picks; after Escape Enter is not consumed so it adds a line break (`commandPalette.test.tsx`) | written with the fix; not run red separately | passed |

Note: the M6b red runs (T231-T233) were not committed separately; the evidence for them is the failure messages logged above.

## M6a2 (project setup command)

| Task | Behavior | Red | Green |
|---|---|---|---|
| T210 | design pass | n/a (docs) | n/a |
| T211 | a watch answers with the location's `SetupChanged` first (none without a record; an ended run's state) | written with the change in `setup.rs`: no separate red run recorded | daemon `setup` lib tests 27 passed |
| T212 | `ws_setup`: set and trimmed, read back, run without a command `invalid_input`, open with no run, run, state and lines pushed, a later client reads the ended run, stop with nothing running `not_found`, stop a sleeping run, second run `busy`, foreign daemon `not_permitted`, foreign location `not_found`, close twice | written with the relay: no separate red run recorded (the request kinds did not exist, so a red run would only have failed to parse) | `ws_setup` 2 passed; `classify` and `client_api` core tests 54 passed |
| T213 | real client: get/set/run/stop requests and refusal reason, follow events for that location only, refused open; mock: command, run, follow, stop | written with the code: no separate red run recorded | protocol jest 188 passed (19 suites) |
| T214 | reducer (open replaces, repeat dropped, hole flagged, new run restarts output, tail kept, refusal, lost); dialog: save, reopen, clear, run disabled without a command, success, failed alert, stop, Polish | written with the code: no separate red run recorded | client jest 96 suites, 783 tests passed; eslint and tsc clean |
| T215 | en and pl strings, user guide | n/a (copy) | pseudo-locale and catalog tests passed |
| T216 | a command the daemon holds is run by `run_setup` and kept by `create_worktree` | `ws_setup` `a_command_the_daemon_holds_survives_a_web_run_and_a_new_worktree` failed: `This project has no setup command.` (`invalid_input`) | passed after `send_setup` stopped sending `None` |
| T216 | a lost daemon pushes `setup_reset` | `a_followed_setup_is_reset_when_its_daemon_is_lost` timed out after 15 s with no reset (relay returned silently) | passed with the reset push; `setup.test.ts` maps it to `disconnected` |

Note: M6a2's tests were written together with the code, so none has a recorded red run; the evidence is the green runs above and a review of what each test would catch.

## M6c1 (default prompt template)

| Task | Behavior | Red | Green |
|---|---|---|---|
| M6c1/T238 | the default prompt template is read and saved over the settings relay (`ws_settings.rs` `the_default_prompt_template_is_read_and_saved`) | written with the code; red after the fact (close-out, 2026-12-05) with `directory.rs` sending `default_prompt_template: None` and `web_settings` answering `String::new()`: failed at `ws_settings.rs:69`, `left: ""`, `right: "Fix {issue}: {issue_title}\n{issue_body}"` | passed with the lines restored |
| M6c1/T238 | `sends the default prompt template as written and reads it back` on the real API (`packages/protocol/tests/real/settings.test.ts`) | written with the code; red after the fact with `RealOrchestratorApi.ts` not sending `default_prompt_template` and reading `""`: failed, the sent frame lacked `"default_prompt_template": "Fix {issue}\n"` | passed with the lines restored |
| M6c1/T238 | Settings field for the default prompt template (`apps/client/tests/settings/promptTemplate.test.tsx`) | written with the code; red after the fact with `PromptTemplateField.tsx` starting from `""`, ignoring `saved` and sending `{}`: `saves the text as written` failed (`Expected: "Fix {issue}: {issue_title}\n"`, `Received: ""`), `starts from what the daemon holds` failed (`Expected: "Work on {branch}"`, `Received: ""`) | passed with the file restored |
| M6c1 late A F1 | a template with an unknown placeholder or a lone brace is refused `unknown_placeholder` / `unbalanced_brace` and not stored (`ws_settings.rs` `a_template_that_does_not_parse_is_refused_and_not_stored`) | written first: failed at `ws_settings.rs:114`, `Fix {issu}`: `left: "settings"`, `right: "error"` (saved as written) | passed with the `PromptTemplate::parse` check in `update` (ws_settings 9 passed) |
| M6c1 late A F1 | the field names the unknown placeholder and lists the valid ones; a lone brace says how to write a literal one; the daemon's text is kept (`promptTemplate.test.tsx`) | written first: failed, the alert read the generic `The prompt template names an unknown placeholder…` (then, before the mapping, `The daemon refused…`) | passed (8 of 8) |
| M6c1 late A F2 | the help says a literal brace is written `{{` or `}}` | written first: failed (help without it) | passed |
| M6c1 late A F3 | a refused save of the same text no longer shows `Saved` (`setDone(false)` at the start of save) | with the line removed: failed, `Expected length: 0`, `Received length: 1` (`Saved` still shown) | passed |

## M6c2 and later

| Task | Behavior | Red | Green |
|---|---|---|---|
| M6c2/T255 | `get_plan_usage` relays the daemon's reading: none held, the headline and threshold, none while plan usage is off, unknown daemon refused (`ws_plan_usage.rs`); `plan_usage_keeps_the_current_windows_and_remaps_the_headline` (`directory.rs` unit); contract round trip (`the_plan_usage_contract_round_trips`) | written with the code, not run red separately (a full red build of the daemon tests was not worth the shared disk); against origin/main the request is `unknown_type` and `web_plan_usage`, `PlanUsage` do not exist, so none compile there | passed |
| M6c2/T256 | `getPlanUsage` on the real client (read, none, refusal) and the mock's `setPlanUsage` (`packages/protocol/tests/real/planUsage.test.ts`) | with `packages/protocol/src` at origin/main: failed 4 of 4 (`api.getPlanUsage is not a function`) | passed |
| M6c2/T257 | status bar plan usage: none while none held, headline and every window to a screen reader, warning in words and bold, Polish, refresh every minute and drop once none (`apps/client/tests/navigation/planUsage.test.tsx`) | with `apps/client/src` at origin/main: failed (`Cannot find module '../../src/features/navigation/PlanUsageStatus'`, suite did not run) | passed (5 of 5) |
| M6a3/T222 | `get_startup`: no file is `configured: false`, unknown daemon `not_found`; policy line, last run with output only for `warned`/`failed`, none for `ok` (`ws_startup.rs`, 2 tests) | test written first, but the red run was not observed: the source edits landed while cargo was still compiling, so the first run already saw the code; passed (2 passed) | passed |
| M6a3/T223 | real `getStartup` sends `get_startup` and maps the reply, with and without `last` (`settings.test.ts`) | written with the code; red not observed (typecheck of `api.test.ts` was red: `Property 'getStartup' is missing`) | passed |
| M6a3/T224 | Start script group: none, policy and never ran, warned run with output, ok run without output, timeout reason, restart note and refresh, Polish (`startupScript.test.tsx`, 7 cases) | written with the component; red not observed | passed |
| M6a3/T225 | en + pl strings; user guide; contract | docs, no test | i18n key parity test passed |
| M6c2/T257 (flake fix) | `planUsage.test.tsx` headline case depended on the time of day: the reset an hour out rendered a weekday near midnight (`resets Sat 12:58 AM`) and failed `resets \d` | clock frozen at local noon (Date only faked), reset 1h on, asserts exact `resets 01:00 PM`; component unchanged | navigation suite passed 3 of 3 runs (29 tests), tsc and eslint clean |
| M6c3/T260 core | `WorktreeFacts::for_worktree` names issue, type, name, branch from a directory name (`prompt_template.rs` test); the prefill contract round-trips (`client_api::messages`) | written with the code; red not observed (the helper was extracted from `ops::prompt_facts`) | see the PR's local checks |
| M6c3/T260 wire | `SessionCreate.first_prompt` round-trips in postcard and JSON (`protocol_roundtrip`, `structured_wire` literals) | red observed: a first `skip_serializing_if` broke postcard (`DeserializeUnexpectedEnd`); fixed to `#[serde(default)]` | see the PR's local checks |
| M6c3/T260 daemon | a wire `SessionCreate` with a first prompt types it into the stand-in CLI (`mcp_default_prompt::a_wire_session_create_types_its_first_prompt`) | written with the code; red is a compile failure on `origin/main` (no `first_prompt` field), a run red not observed (shared build lock) | see the PR's local checks |
| M6c3/T260 orchestrator | `render_prompt_template`: no template no text; template rendered for a new worktree with and without the title; unknown location `not_found`; `create_session.prompt` reaches a structured CLI as its first user message (`ws_prompt_prefill.rs`) | written with the code; red observed after the fact (review B round 2): with `crates/micold-core/src` and `crates/micold-daemon/src` put back to `origin/main`, both tests fail (the render answers an `error`, not `rendered_prompt`; the CLI never gets the first prompt); the render test fails at its first assertion, so its title and `not_found` cases were not seen red on their own | see the PR's local checks |
| M6c3/T260 client | real `renderPromptTemplate` and `createSession({prompt})` frames, blank prompt dropped; mock render and its parse refusals (`promptPrefill.test.ts`, 4 cases); dialog: render for the new worktree and title, field only for an agent, typed text kept and sent exactly, terminal sends none, no title after the branch was renamed, a late render keeps typed text, a failed render still starts, Polish (`promptPrefill.test.tsx`, 7 cases) | red observed after the fact (review B F2): with the five client and protocol source files put back to `origin/main` both suites fail; with the `!edited.current` guard removed the late-render case fails (1 of 7) | client and protocol suites green; full client jest 103 suites and protocol 21 suites green |
| M6a2b/T219 | a saved setup command is read back and run after an orchestrator restart and a daemon restart (fresh daemon state); a cleared one stays cleared (`ws_setup.rs` `a_saved_command_survives_an_orchestrator_and_a_daemon_restart`) | red observed before the wiring: `kept across restarts: {"command":null,...}` (1 failed, 4 passed) | passed (5 passed); upgrade chain fixture v0005 added |
| M6a2b/T218 | `newFailure`: nothing until live, a failure present at opening is a baseline, a later failure told once, nothing while down (`run.test.ts`, 3 cases) | red observed: `newFailure is not a function` (source stashed) | passed |
| M6a2b/T217, T218 | row tag *Setting up…* / *Setup failed* (alert), one notification opening the Setup dialog, none for a run already failed at load, one follow per location shared with the dialog, Polish (`setupTag.test.tsx`, 5 cases) | red observed: `Unable to find an element with testID: location-setup` (source stashed); two cases were red for a test bug (`mock.orchestrator` for `mock.api.orchestrator`), fixed in the test | passed (tests/setup 18 passed) |
| M6a2b/T221 | stack e2e `e2e/stack/setup.spec.ts`: save (waits for the save to finish), run, output, failure flagged and tagged, command read back after a reload | e2e, no red phase; first local run failed on a test locator (`getByText("Saved.")` also matched the hint), fixed with `exact`, `project-setup-close` and the output Run already shows | passed locally in Chromium (Chrome channel), 4 runs (the last with `projects.spec.ts`, after review A r3); Firefox and WebKit not installable here, CI runs them |
| M6a2b/T217 (review A r1 F1, r2) | `followSetup` (`follows.test.ts`): one follow for several readers, closed with the last; a joining reader opens a follow refused for a passing reason (timeout) again, before it reads; a refusal that will not pass (`not_found`) stands | red observed for the retry case: `Expected length: 2, Received length: 1`; the shared-follow case passed at once (the shared follow existed); the `not_found` case was written with its code | passed (tests/setup 21) |
| M6a2b/T219 (review A r1 F2) | forgetting a project forgets its kept command (`forgetting_a_project_forgets_its_setup_command`) | red observed: `forgotten with its project: {"command":"echo kept",...}` | passed |
| M6a2b/T219 (review A r1 F2) | forgetting an offline daemon forgets its projects' commands (`forgetting_a_daemon_forgets_its_setup_commands`) | red observed with the `forget_setups` call disabled: panicked at the `forgotten with its daemon` assertion (6 passed, 1 failed) | passed; one later run timed out waiting for *offline* (the clock moved before the link loss was seen), so the test now advances the clock until the daemon is listed offline; 3 of 3 runs passed |
| M6a2b/T219 | `SqlSetupStore` keeps, replaces, clears, forgets per daemon, per tenant (`db::setup` lib test) | written with `forget_daemon`; red not observed | passed |
| M6a3b/T227 | protocol 101 (100 before the merge of origin/main, #2126 took 100): `StartupScriptGet`, `StartupScriptSet` (inline, by path, removal) and `OperationResult::StartupScript` round-trip; version pins moved (`protocol_roundtrip.rs`, `schema_hash.rs`) | written with the code; red observed only for the two version pins after the bump (`left: 100, right: 99`) | passed (79: `--test main protocol_roundtrip schema_hash`; 55 for `protocol_roundtrip` alone) |
| M6a3b/T228 | `startup_edit.rs`: render keeps every other line and `env_file`, removal, refusals (blank, over 64 KiB, relative path, relative shell, timeout 3601), inline file written and read back, moving to a path removes it, missing file and sandbox kind refused, nothing written on refusal (12 tests after review A, 13 with review B F4's) | written with the module; red not observed live. Red run after the fact (review B r1 F2): with `check_form` accepting anything, `editable` always true, `put_back` a no-op and the move-off removal skipped, `cargo test -p micold-daemon --lib startup_edit` failed 5 of 13 (`render_refuses_what_would_not_load_or_makes_no_sense`, `a_refused_write_puts_the_old_inline_script_back`, `write_keeps_an_inline_script_beside_the_file_and_reads_it_back`, `the_inline_file_spelled_through_dot_dot_is_read_and_removed_as_inline`, `write_refuses_a_missing_script_file_and_a_sandbox_daemon`) | passed (13) |
| M6a3b B r1 F4 | the inline file named through `..` reads as inline and is removed when moved off (`the_inline_file_spelled_through_dot_dot_is_read_and_removed_as_inline`) | red observed before the fix: `left: Some(File(".../sub/../web-startup.sh"))`, `right: Some(Inline("echo hi\n"))` | passed (13) |
| M6a3b/T229 | `/api/ws`: read as edited, inline write and file beside the config, `restart_needed` after a write, `invalid_startup`, removal, `not_permitted` for an unseen daemon, no file is `editable: false` and `not_editable` (`ws_startup.rs`, 2 new tests); classify sample | written with the relay; red observed for the classify sample (`set_startup_script does not parse`) | passed (5 of 5 in `ws_startup`, 55 client_api) |
| M6a3b/T241 | real `getStartupScript` / `setStartupScript` map both ways, `null` removes (`settings.test.ts`) | written with the code; red run after the fact: with `RealOrchestratorApi.ts` at origin/main, failed 1 (`api.getStartupScript is not a function`) | passed |
| M6a3b/T242 | Edit form: inline write then restart note, opens with a path, bad timeout blocks Save, remove, refusal keeps the form, read-only daemon in Polish (`startupScript.test.tsx`, 4 new cases) | written with the component; red run after the fact: with `StartupScript.tsx` at origin/main, failed 4 of 11 (the 4 new cases) | passed (11) |
| M6a3b/T243 | en + pl strings, refusal reasons, user guide, contract, daemon.md | red observed: `refusal-reasons.test.ts` listed two unknown reasons until the list was updated | i18n suite passed (107) |
| M6c3b/T266 core | `entries(events, raw)`: without `raw` only the prose; with it, thinking and each CLI line no entry shows (init, unknown block, status, unrecognised, compaction, reset, control answer) in order, deltas and daemon notes left out (`client_api::content` 2 tests); contract round-trip with `raw` and the `thinking`/`raw` kinds | red observed: with `raw` accepted but ignored, `left: [(1, Assistant, Text, "ok")]` against the nine entries; then one expectation corrected in the test (an unknown block of an assistant message is the assistant's) | passed (58 client_api) |
| M6c3b/T266 orchestrator | `open_transcript` and `read_session` with `raw` carry a status line in the history and live, without it none (`ws_structured::raw_events_are_shown_only_when_asked`) | red observed: with `raw` parsed but not passed on, `transcript_opened` had `entries: []` against the status line | passed (ws_structured 6) |
| M6c3b/T266 protocol | real client sends `raw: true` only when asked (`open_transcript`, `read_session`); mock: thinking and init line only with `raw`, numbered from 1, live entries numbered on; `readSession` with and without (`rawEvents.test.ts`, 4 cases) | red observed: 3 of 4 failed (the default case passed, as it should) | passed (protocol 199) |
| M6c3b/T266 client | "Show raw events" switch: opens with `raw: false`, again with `true` and back; thinking shown, raw line collapsed under *Raw event*; mock end to end; Polish (`rawEvents.test.tsx`, 3 cases) | red observed: 3 of 3 failed (no switch); one assertion fixed in the test (Paper's switch carries `value`, not `accessibilityState`) | passed (tests/transcript and i18n 174) |
| M6c3b/T266 review A F1 | after switching `raw`, the real client drops an earlier open's `transcript_opened` and pushes whose `raw` differs (`rawEvents.test.ts` "drops what the earlier relay still had in flight"); `transcript_entries` echoes `raw` (`ws_structured` assertion, contract round-trip) | red observed for the client case: 1 failed (the stale history and push reached the new stream); the Rust echo assertion written with the code, its red observed after the fact (review B F3): with the relay's `raw: false`, `raw_events_are_shown_only_when_asked` failed at `a raw relay says so on its pushes` | passed (protocol 200, ws_structured 6) |
| M6c3b/T266 review A F3, F4 | with `raw`, a message with nothing to show is its line, empty thinking none (`content` test, event 10) | written with the fix; red observed after the fact (review B F3, cases as reworked in round 2: events 10 to 12): with both fallbacks disabled the content test failed, `left` ending at `CONTROL` | passed (58 client_api) |
| M6c3b/T266 review A r2 | real client: an orchestrator that ignored `raw` (answer without it) keeps live entries; a reset of the relay with the other `raw` is dropped (`rawEvents.test.ts`, 2 cases); `transcript_opened` and `transcript_reset` echo `raw` (contract round-trips, `ws_structured` assertion); with `raw`, empty thinking alone shows nothing and a message without blocks (assistant, user) is its line (`content` test, events 10 to 12) | red observed for both client cases (2 failed); the Rust changes written with the code, reds observed after the fact (review B F2, F3): with the open's `raw` forced false, `raw_events_are_shown_only_when_asked` failed at `the open says it shows raw entries`; with the reset's `raw: false`, the lag test (now opened with `raw`, review B F2) failed at `reset["raw"]`; the content fallbacks as in the F3, F4 row | passed (protocol 202, client_api 58, ws_structured 6) |
| M6c3b/T266 review A r3 | with `raw`, an assistant message with an `error` and only empty thinking is its line (`content` test, event 13) | red observed after the fact: with the `error` condition reverted, the content test failed (1 of 5) | passed (58 client_api) |
| M6c3c/T268 | `client_api::content`: a subagent's entries carry `parent_tool_use_id`, a tool result its call's `tool_use_id` (`a_subagent_s_entries_name_its_run_and_a_tool_result_names_its_call`) | red observed: `E0609 no field parent_tool_use_id on ContentEntry` | passed (57 client_api) |
| M6c3c/T268 | stream-json lines (the fake CLI's shape) parsed into entries keep the tree (`a_subagent_run_parsed_from_stream_json_keeps_its_tree`) | written after the mapping; red observed after the fact (review B F5) with the entry's parent dropped as on origin/main: `left: [.., (None, None), ..]`, `right: [.., (None, Some("toolu_1")), ..]` | passed |
| M6c3c/T268 | `spawnTree` nests agent calls, reads type and description, keeps orphans in the main flow, a cut input is untyped; header tree en + pl (indented, replaces the hook rows), fold and nested fold, a run with a pending prompt opens (`spawnTree.test.tsx`, 6 cases) | red observed: `Cannot find module ../../src/features/transcript/spawnTree`; then 2 of 6 red (style read, presses outside `act`), test fixed | passed (68 transcript) |
| M6c3c/T268 | mock: a prompt mentioning "subagent" runs an Explore subagent whose entries name its run (`mock.test.ts`) | red observed: `Expected - 2, Received + 4` (no run) | passed (203 protocol) |
| M6c3c/T268 | stack e2e `structured.spec.ts` US3 (FR-040): the run in the spawn tree, folded, opened (fake CLI streams a Task call and its subagent) | e2e, not run locally (no Playwright browsers in this cloud thread); CI's stack job runs it | — |
| M6c3c A r1 (F1, F2, F3, F4) | a run ends when a turn outcome follows its call; a repeated call id starts one run; a run reopens for a new prompt after the user folded it and stays open after the answer (`spawnTree.test.tsx`, 2 new cases and the pending case extended) | red observed with `spawnTree.ts` and `TranscriptView.tsx` at the first commit: 3 of 8 failed | passed (8) |
| M6c3c A r2 (F1, F2, F3, F4) | an unreadable line (status without usage) ends no run, an ended session ends all; an entry joins a run only after the run's call (no cycles); a prompt waiting in a folded or nested run shows under the fold, once for a repeated call block (`spawnTree.test.tsx`) | red observed with `spawnTree.ts` and `TranscriptView.tsx` at 5e73af26f: 3 of 9 failed | passed (9; transcript 71) |
| M6c3c A r3 (F1, F2, F4) | `ContentEntry.turn_end` on a turn outcome only (`content.rs`: the outcome test asserts it, the in-order test asserts no other entry has it); a run's prompts are drawn once under its fold's header, the same card open or folded, with its outcome (`spawnTree.test.tsx`) | red observed: Rust `E0609 no field turn_end`; client with `spawnTree.ts` and `TranscriptView.tsx` at 5f64e10b3: 2 of 9 failed | passed (core client_api 58; transcript 71; protocol 196) |
| M6c3c B r1 (outside the rubric) | a subagent's prompt as role `assistant`: built and seen red then green, then reverted after the scoped re-review (the same rule relabelled interrupt marks, and the desktop builder labels these `user`) | — | reverted |
| close-out (M6c3b A r5 follow-up) | `client_api::content`: with `raw`, an unrecognised line whose top-level `type` is `control_response` is left out (`a_control_response_that_failed_to_parse_never_reaches_the_raw_entries`) | red observed: `assert_eq` failed, the unparsed answer was a `raw` entry | passed (content 10) |
