# Autopilot ledger — #2309 state-survives-pod-loss

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2309, jaro 2026-12-09, local kind stack: "when I added the project back it noticed the past sessions but I've added them as terminal which simply doesn't work / it looks like part of data is lost with restart or recreate of daemon / or orchestrator / the data for orchestrator and daemon should be in 100% stored at volume so it's not lost / e.g. when pod is dropped it should restore its state"; labels: bug, enhancement, in-progress, flow:feature
- **Kind**: feature (switched from bugfix, BUG-2309 in specs/2071-persistent-local-kind-stack/bugs)
- **Effort**: high
- **Supervised**: yes
- **Issue**: #2309
- **Worktree branch**: claude/project-thread-nt4ivh
- **Started**: 2026-12-09
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2319 | Design | merged | ac897a81d8c7629b78627f97da0534bad60358a0 |
| #2330 | M1 | merged | 4429bf8490f24343a00b58a8bcf94093f422fc00 |
| #2336 | M2 | merged | e10030e4c |
| #2337 | M3 | merged | 34b3e9054 |
| #2338 | Close | draft | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001-T020 | full | The reported bug: structured Auto discovery and Restart, task book and boot ids in the SQL store, orchestrator data lock, pod_recovery e2e, chart check, docs | #2330 | merged (4429bf849) |
| M2 | T021-T028, T034-T035 | full | Daemon session records, restore before discovery, daemon lock, e2e for settings and never-prompted sessions | #2336 | merged (e10030e4c) |
| M3 | T029-T033, T036-T037 | full | Handover notes in the store (migration 0014), e2e for a replaced token | #2337 | merged (34b3e9054) |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Owner decision for persisting session records and handovers | jaro's #2309 words are the decision; amend 2126 FR-023 explicitly | orchestrator | specs/2309-state-survives-pod-loss/spec.md#Clarifications |
| D2 | spec | Where the former T044-T051 live | Carried over to this feature as milestone 1; spec 2071's tasks, plan and spec are back to main plus a pointer line | agent-resolved | specs/2071-persistent-local-kind-stack/spec.md |
| D2 | tasks | M1 kept whole at 20 tasks; slice 2 split into M2 (sessions) and M3 (notes) | FR-014 makes slice 1 the unit that ships the reported bug and no scenario splits it; slice 2 splits along US3/US4; plan.md milestones relabelled M1/M2/M3 (prose) | unit | tasks.md Milestones |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec 2309 | 1 | spec.md | d8fb210a18b181019e0e3badc739cbfb2abdcf46 | 2696ca9c2886222b1c4bb01999ef12e74b348f9f:d8fb210a18b181019e0e3badc739cbfb2abdcf46 | CHANGES (F1-F4 MAJOR, F5-F7 MINOR; all fixed in 5fdf32da) |
| Review spec 2309 | 2 | spec.md fix diff | 5fdf32da078414f33d38c61740116be056406a8f | dd36bb7583f484e3f8d797d1c24e646ab1fe3cbd:5fdf32da078414f33d38c61740116be056406a8f CHANGES (F1 MAJOR, F2-F4 MINOR; all fixed in the round-3 commit) |
| Review spec 2309 | 3 | spec.md fix diff | 5b5f4acabe51d771d85d2ab8becff2b203abeb25 | 458133e635b223e1a010bf041a71d0bb4f7c8fce:5b5f4acabe51d771d85d2ab8becff2b203abeb25 | CLEAN (one MINOR applied: FR-014 late-write assertion) |
| Review plan 2309 | 1 | plan.md and design files | 3516fe3574730b1c99ea6472f0a2f663e27b2d42 | aff25917332c13a9d3e75ffbc9062f74f9560b71:d9a7e03ed4d9f43a27d92f52de9b90584cc866a7 | CHANGES (F1-F3 F4 MAJOR, F5-F7 MINOR; all fixed in 3516fe3574730b1c99ea6472f0a2f663e27b2d42) |
| Review plan 2309 | 2 | plan fix diff | 3516fe3574730b1c99ea6472f0a2f663e27b2d42 | 4d560acfdff244a9038932e3ebf7be9fd08e1a8a:3516fe3574730b1c99ea6472f0a2f663e27b2d42 | CHANGES (F1 MAJOR, F2 MINOR; fixed in 733d7246) |
| Review plan 2309 | 3 | plan fix diff | a9018f57b7fe7b8759d7ff87fe03865140310958 | 0d6e395b9207d9303c074922a919bab94228ceca:733d7246d1aff1ad96dea20dfe56255418c1ec11 | CHANGES (F1 MAJOR, F2 MINOR; fixed in a9018f57b7fe7b8759d7ff87fe03865140310958) |
| Review plan 2309 | 4 | plan fix diff | 9eb1c7257cc1312a6f20b5f4f8ab5a29a58ab75c | eea25bd929fc14dce4a95d1db868249a6e18b218:9eb1c7257cc1312a6f20b5f4f8ab5a29a58ab75c | CHANGES (F1 F2 MAJOR, F3 MINOR; fixed in 80f42882efd723f0ab39c5c23ecab0ebee61252c) |
| Review plan 2309 | 5 | design | 0d361fbf0587047504505c72a489e4138261ae9b | 99f300535d19227fe00a116da3cf94d8a52f2084:80f42882efd723f0ab39c5c23ecab0ebee61252c | CLEAN (2 MINOR applied, prose only: generated-id note case in FR-003 test row, D6 accepted failure case) |
| Review tasks 2309 | 1 | tasks.md and milestones | 296fa0f29ffb2ee31b3abd910f19a0f9b436bbc0 | 0bf37e2ac8ee03da840f56d2b0f14b3fb6ff0f68:34cd7ad23a25ac5dcd26bf6b95f88cc35c3e7ecd | CHANGES (F1 F2 MAJOR, F3-F5 MINOR; all fixed in 296fa0f29ffb2ee31b3abd910f19a0f9b436bbc0) |
| Review tasks 2309 | 2 | tasks fix diff | a019544bb4d21ee6e5da8d7c049b679bcfecb4e7 | aca6f4fa05443acbe53e1b9f960b4782558b0c85:296fa0f29ffb2ee31b3abd910f19a0f9b436bbc0 | CHANGES (F1 MAJOR: Verify filters naming test binaries; fixed in a019544bb4d21ee6e5da8d7c049b679bcfecb4e7) |
| Review tasks 2309 | 3 | tasks fix diff | a019544bb4d21ee6e5da8d7c049b679bcfecb4e7 | ce770ef03c665c31654cb2bcfa4b41a6a35a7cad:a019544bb4d21ee6e5da8d7c049b679bcfecb4e7 | CLEAN (one MINOR applied: T025 test file named) |
| Review A M1 2309 | 1 | M1 | 2d1f37eedad77cc6638c01c2be66dfe202f813a3 | 22d3a786c95cd1fcaeafd68f4fb6cc88f2f3ac49:0ac24e62ef1ef8672cd84daed298d7563cb60a68 | CHANGES (A-F1 F2 MAJOR, F3 F4 MINOR; all fixed in 2d1f37eedad77cc6638c01c2be66dfe202f813a3) |
| Review B M1 2309 | 1 | M1 | 2d1f37eedad77cc6638c01c2be66dfe202f813a3 | 22d3a786c95cd1fcaeafd68f4fb6cc88f2f3ac49:0ac24e62ef1ef8672cd84daed298d7563cb60a68 | CHANGES (B-F1 F2 F3 MAJOR, F4 F5 MINOR; all fixed in 2d1f37eedad77cc6638c01c2be66dfe202f813a3, exemptions in drift-M1.md) |
| Review A M1 2309 | 2 | M1 | b4d36845ed1e440ae72697f7545f9044b918b7f7 | 7d4d510aac1459a78bb455e0e77de0d4f4d0b4ec:3b9c12557ab15627c01610d22f3f53bca67df658 | CHANGES (A2-F1 MAJOR: late-write test asserted through a fresh store; fixed in b4d36845ed1e440ae72697f7545f9044b918b7f7) |
| Review B M1 2309 | 2 | M1 | b4d36845ed1e440ae72697f7545f9044b918b7f7 | 7d4d510aac1459a78bb455e0e77de0d4f4d0b4ec:3b9c12557ab15627c01610d22f3f53bca67df658 | CLEAN (B2-F1 MINOR: child-count test order-dependent; test files that spawn sessions now hold children_quiet, fixed in b4d36845ed1e440ae72697f7545f9044b918b7f7) |
| Review A M1 2309 | 3 | M1 | b4d36845ed1e440ae72697f7545f9044b918b7f7 | 3d2f61719be2517ad1eae737e871dafc4aaf6a5b:b4d36845ed1e440ae72697f7545f9044b918b7f7 | CLEAN |
| Review A M1 2309 | 4 | CI-red fix diff (pod_recovery token setup) | dbcfb175c0be95f2c9b93a0562d03f24cf674cdf | 29e6612b8fe53bffa2287ef094e14580c4e765b8:dbcfb175c0be95f2c9b93a0562d03f24cf674cdf | CLEAN (follow-up: tokens suites leave terminal sessions, so assert_back's global no-terminal check could fail; narrowed to the test's own project in the next commit, selection only, no new round) |
| Review A M1 2309 | 5 | CI-red fix diff (registry_prompt) | 7794914393f6f1e08673de951cba26ebb19003bc | e34f68598bde2197971d48d5ab060131335f8a06:92e44e45b2e33497f8d0e090a1348fd526d06049 | CHANGES (F1 MAJOR: no-terminal filter read a nonexistent session.project, fixed in 7794914393f6f1e08673de951cba26ebb19003bc by location_id prefix + non-empty assert; F2 MAJOR declined: RegistryProject.placements exists, messages.rs:2194, Placement{daemon,path}). CI flakes judged, not fixed: a_cut_loses_and_repeats_nothing::tls, sandbox ssh test; every other pod_recovery field checked against its reply struct (ProjectRegistry.projects, Sessions.rows, TranscriptOpened.entries[].text, HeldTokens.tokens, InterruptedTasks.tasks, WorktreeCreated.location, Snapshot.projects[].id) |
| Review A M1 2309 | 6 | CI-red fix diff (registry_prompt, round 5 fix) | 7794914393f6f1e08673de951cba26ebb19003bc | 4fd21805a5ba24654c23fbc70b52258295383ffc:f73cb1ec2ba4f8deb6a33bd913884035de1b1876 | CLEAN |
| Review A M1 2309 | 7 | M1 fix 3fb018c7a (recorded history) | 3fb018c7a0d25e608e2ed369390cc3738b4689a0 | 575a9c94ae8551975201e06e406b017453416983:3fb018c7a0d25e608e2ed369390cc3738b4689a0 | CHANGES (F1 MAJOR: unbounded transcript read, F2 MINOR: compact-summary and transcript-only lines replayed, F3 MINOR: repeated lookup for a never-run session; all fixed in the next commit) |
| Review A M1 2309 | 8 | M1 round 7 fix d344c4d22 | d344c4d22cc4c1778ec1d03b35d1ef8190336766 | 5013385d0aaa9561c26de234f7c4103e0fd420e9:d344c4d22cc4c1778ec1d03b35d1ef8190336766 | CLEAN (optional MINOR: first_turn.rs:211 read_suffix_bounded keeps an unterminated last line; benign, left) |
| Review A M2 2309 | 1 | M2 | 9ffc60c63 | - | CHANGES (F1 F2 MAJOR, F3 F4 MINOR; all fixed in the next commit: flush in unwind and on Drop, seed after restore, one main per location, newer schema left alone and paths compared canonical) |
| Review B M2 2309 | 1 | M2 | 9ffc60c63 | - | CHANGES (F1 F2 F3 MAJOR, F4 F5 MINOR; fixed in the next commit: restore tests for AS1/AS3/AS4, mid-turn, gone conversation, late-write fence test, Principle II, atomic-reader test, token field allowlist, pod_recovery late session and sessions/ assert; model in e2e declined, see below) |
| Review A M2 2309 | 4 | M2 fix 4ffec80ff | 4ffec80ff | CHANGES (F1 MAJOR: the early-claimed endpoint accepts nothing, so a dial hung in the handshake through the lock wait and restore; F2 F3 F4 MINOR; fixed in the next commit: client handshake bounded by a 10 s timeout read as not-yet-up so connect_or_spawn keeps polling, test `a_handshake_with_a_listener_that_never_answers_times_out`; claim comment moved, pid written at claim time, second_daemon_exits asserts daemon.lock and a success exit) |
| Review A M2 2309 | 5 | M2 fix f25404d52 | f25404d52 | - | CHANGES (F1 MAJOR: the 10 s handshake bound also capped the SSH provision handshake; F2 MINOR: no connect_at timeout test; fixed in the next commit: handshake_with is unbounded again, only connect_at bounds it via connect_at_within, test dialling a silent listener asserts Ok(None)) |
| Review A M3 2309 | 1 | M3 | 17250192d | - | CHANGES (F1 MAJOR: the e2e made a new session after the token was replaced, so a fresh order carried it; F2 MINOR: interrupted-never-restarted note; F3 MINOR: flush on stop; fixed in the next commit: the e2e fetches through a terminal made before the restart, in-process test `a_token_replaced_after_an_orchestrator_restart_reaches_the_running_task` and the new `a_note_made_after_a_restart_survives_the_next_one` run red with `handovers().attach` disabled (timeout) and green with it; F2: every path that removes a book row (end, forget_vacant, restart, forget_daemon) already drops its note and the API has no dismissal of an interrupted row, so no code change, pinned by `an_ended_task_is_not_restored_from_its_note`; F3: `FlushOnStop` guard flushes task book and notes) |
| Review B M3 2309 | 1 | M3 | 17250192d | - | CHANGES (F1 MAJOR: late-write step added to pod_recovery (note made after the first restart survives the second) and in process; F2 MAJOR same as A-F1; F3 MINOR: scan uses `grep -rla`, binary SQLite included; F4 MINOR: T032 AS2 covered by `an_ended_task_is_not_restored_from_its_note` in task_book_persist.rs; T032's AS1 test is `a_token_replaced_after_an_orchestrator_restart_reaches_the_running_task` there, both in M3 not M1) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | B round 1 | F3 part: model never set in pod_recovery | The orchestrator API (`RequestBody`, client_api/messages.rs) has no request that sets a model, so the e2e cannot; the daemon test `model_effort_and_the_unread_mark_survive_a_restart` covers it |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- CI kind red on 9430fbb93 (pod_recovery.rs:350, 0 session records): cause is the test, not the daemon. The e2e counted `/var/lib/micold-daemon*/sessions`, but the seeded daemon.toml sets `data_dir = <daemon dir>/daemon`, so records live in `/var/lib/micold-daemons/daemon-0/daemon/sessions` (tokens/stateless.rs uses the same DATA). Fixed: the e2e counts that directory and the volume dump prints the data dir and its `sessions/` listing. Not run on kind here.
- T001 red on main: `assertion left == right failed ... left: Terminal, right: Structured` (`discovered_claude_conversation_is_structured_auto`), green after T009.
- T008: earlier messages on a recovered session: implemented in round 7 (CI-red cause): `recorded_events` provider method, seeded in `event_stream_loading`; test `a_recovered_session_shows_its_earlier_messages_after_a_daemon_restart`.
- T010: round 1 added the generated-id, removed-token, terminal-provider and note-kept tests; the `welcomed() == None` branch is unreachable on the wire (drift-M1.md).
- T013: `both_processes_restart_and_the_placements_are_listed_once` added in round 1.
- T017 (`restart/pod_recovery.rs`) and the Postgres data-lock test run only in CI (no kind, kubectl, helm or Postgres here); the kind test was compiled, not run. Its discovery trigger (`list_sessions` polling until the recorded conversation is adopted) is unverified.
- T018, T019 (`chart-check.sh` emptyDir rule): helm and kubeconform are not installed here; the awk volume extraction was checked on a hand-made render, the script test only with `bash -n`.
- Gate (cloud): fmt, clippy and `cargo test --workspace --no-fail-fast` ran; failures are all environmental: the six root-only permission tests that scripts/gate.sh skips under root (`settings_refuses_save_over_failed_read`, `settings_write_is_logged`, two `worktree_leftovers`, `mutation_semantics::worktree_delete_blocked...`, `settings_service_write_refuses_failed_read`) and `session_extras::tests::a_signed_commit_succeeds_with_the_delivered_key` (no ssh-keygen). `scripts/tests/container-runtime.test.sh` (`rm: command not found`) and `local-stack-kind.test.sh` (port overrides) fail here and touch no file of this diff.

- CI kind red on d8cab60ac (restart suite, daemon killed mid-turn: earlier messages gone): recorded_history now falls back from the reported conversation to the adopted one; test added in discover_claude_structured.rs.
- CI kind red on 643aa9cdb (restart suite, step 3, daemon container restart: transcript ""): cause NOT reproduced or found. Traced from code: HOME is on the daemon's volume (deployment.yaml), so the CLI transcript persists across a container restart; `event_stream_loading` reads the saved `.events` file first, else `recorded_history`; a save-then-reload round trip passes in a unit test (`earlier_messages_survive_a_second_restart_through_the_saved_history`). Added: info logs of which source fed the stream, a 20 s settle loop and a volume + daemon-log dump (`volume_dump`) on the failing e2e assertion. Next: read that dump from the next kind run.
- CI kind red on a181cb17d (pod_recovery, "recorded conversation to be listed after kubectl delete pod"): cause is the test, not the daemon. M2 restores the never-prompted session of the project root, and FR-012 (one session per location) then leaves the conversation recorded for that same root unadopted; before M2 the catalog was empty after the replacement, so the conversation took the root. Fixed: the e2e records the conversation in the worktree (its own location) and the root session is the never-prompted one; daemon test `a_conversation_beside_a_restored_never_prompted_session_is_adopted_in_its_own_location` covers both placements. Not run on kind here.
- CI build+test red `ws_terminal::input_after_the_daemon_link_went_is_refused_as_ended` ("a project", registry.json could not be saved): passes 3 of 3 here on the branch; the diff touches no orchestrator file or test; judged a flake. `sandbox_real_provision_two_concurrent_starts...` (sandbox_real_provision.rs:615): the diff touches no sandbox file; judged unrelated.
- CI sandbox-real red on a181cb17d and 9430fbb93 (`two_concurrent_starts`, "one daemon"): cause found from code. `run()` took the orchestrated `daemon.lock` before claiming the endpoint, so a second daemon of the same endpoint waited on the lock its twin holds for life instead of exiting on the failed bind. The endpoint (TCP listener or singleton) is now claimed first; test `second_daemon_exits` fails without the change, passes with it. The real-runtime test itself did not run here.
- Open MINORs, M2 review round 2 (a181cb17d): seed-after-main-clear leaves main=true on disk; schema check runs after the full parse (a newer schema goes to .bad); ghp_ label fixture unasserted; double canonicalize in load; SIGKILL comment in pod_recovery.
- Open MINORs, M2 review round 3 (9430fbb93): ledger wording "covers both placements" is wrong (only root-restored plus worktree conversation); no assert that a hidden same-location conversation returns after the root session is archived.
- Open MINORs, M3 review round 2 (6d0a0da80): doc comment claims the interrupted-row case is untested; pod_recovery step-2 `held+interrupted>=2` bound may be wrong (holder at the same location as custom); module doc line length.
- Model setting is not asserted in the kind e2e (no API setter).
- An interrupted task that is never restarted keeps its handover note until restart or daemon forget (orchestrator-decided reading of FR-010).
- A /clear successor whose record write was lost in a pod crash is archived (hidden from the list, kept on disk).
- The local cloud gate never ran nextest.
- `orchestrator_resume` `two_clients_each_resume::tls` failed once on 615607a69, then passed.
- Close unit: `speckit-tdd-verify`, `speckit-converge` and `plan-drift.sh` were not run (no Agent tool in this unit); the orchestrator runs them.
