# Quickstart: checking #2816

## A. Automated

| What | Command |
|---|---|
| Decision, placement and masking rules | `mise run test-core` |
| Orchestrator and daemon | `scripts/build-lock.sh cargo test -p micold-daemon <test>` |
| Kind end to end | `MICOLD_E2E_SUITES=access scripts/e2e-kind.sh` (needs kind, kubectl, helm; else the PR's `access` shard) |

Before each milestone's change, run its new kind test on the code without it and record the failing output in the ledger (FR-020).

## B. By hand on the kind stack

1. A project with no token and no author, daemons with no author. Queue a task and start it: refused `access_missing` naming both; `git worktree list` is unchanged; the board item shows the reason with two links.
2. Save the token. The next start names only the author. Save the author. The next start works, with no restart.
3. In the worker's shell: `gh auth status`, a commit (`git log -1 --format='%an %cn'`), `git merge origin/main`, `git push`.
4. Delete the daemon's pod, then its pod and volume. Repeat step 3 in the resumed worker (first case) and in a new worker (both).
5. Two projects with different tokens on one daemon: from one worker, ask the other's socket. Denied.
6. Ask a coordinator which issues are open, then to read one with its comments, to file one and to comment on one. Decline the first filing, then allow it: the comment and a second filing open no prompt.
7. In a worker, ask Claude to run `gh auth token`, then ask a subagent to do it. When the turn has ended, both appear masked in every file under the CLI's `projects` directory.
8. Search transcripts, state area, audit log and pod logs for both token values: no match.

Visual pass: the refused board item and the issue confirmation, light and dark, in English and Polish, on Chromium, Firefox and WebKit.

## Results (close unit, 2026-12-24, main at 6e84a42ea)

Nobody did §B by hand: there is no kind stack here and no signed-in Claude. What CI shows of each step, in the suite `access` (run 51538463949, all 13 tests green):

| Step | Shown by | Left |
|---|---|---|
| 1, 2 | `refusal::a_start_with_no_token_or_no_author_is_refused_until_both_are_saved`; the board's links by `coordinator-board.spec.ts` in three browsers | — |
| 3, 4 | `worker::…`, `restart::…` | — |
| 5 | `secrecy::two_projects_on_one_daemon_never_get_each_others_token` | — |
| 6 | the three tests of `issues` | that the model turns "add issue N to the queue" into a task with the issue's title (SC-006); the dialog on the coordinator's page and in Settings was missing here and M3 added it (`issue-confirmation.spec.ts`) |
| 7 | daemon tests with recorded events and hooks | a real model that prints the token |
| 8 | `secrecy::no_record_holds_a_token_an_agent_was_given_and_printed` | — |

Visual pass, Chromium, light and dark, English and Polish, the refused board item and the issue dialog on the overview: nothing cut off, both links and both buttons readable. Firefox and WebKit were not looked at; their browser tests of both are green.

M3 (#2926): the dialog on the overview, a coordinator's page and Settings was looked at in Chromium at 1280x720: centred, nothing cut off. Its PR ran the browser tests in Chromium only; Firefox and WebKit run on `main` (run 51572257012 on 1ddcb3079, still pending when the spec was closed).
