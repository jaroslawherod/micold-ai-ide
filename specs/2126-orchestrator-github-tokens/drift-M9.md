# Drift in M9 (stateless daemon)

## Decisions

- **The `tasks` table of data-model.md is not built.** The `TaskBook` (`orchestrator/task_book.rs`)
  is in memory and lives in `Shared`, beside the hand-over notes (which moved from `InProcess` to
  `Shared` so `link.rs` can forget a restarted daemon's notes). A restarted orchestrator has no
  earlier `boot_id` to compare, so a stored row would never be marked interrupted; the daemon dials
  again with a new `boot_id` and holds nothing, and the orchestrator holds no tokens either (the
  hand-over notes are in memory too).
- **Restart sends the location order again and the user starts the sessions again.** A stateless
  daemon keeps no session record to resume, and an agent re-run repeats prompts, so Restart only
  gives the daemon the task and a fresh token. The row keeps the project's identity and path (the
  daemon forgot its projects with the restart; the order brings the project back through
  `adopt_ordered_project`).
- **A restarted daemon with an empty catalog is given its placed projects again** (part 4, owner's
  card, recommended option): `link.rs` notes a changed `boot_id` (`TaskBook::observe_restart`) and
  spawns `relist_placed`, which reads the registry's placements on that daemon and, when the
  daemon's `Welcome` lists no project, adds each path (`InProcess::relist_placed`, the open-project
  gate of `add`; retried five times, a second apart, while the daemon is not answering). Sessions are
  not resumed. A project added after migration has no placement (only migration and `update_project`
  write them), so it is still added again by hand: follow-up for the owner.
- **A worktree order is re-sent by the orchestrator** (`Directory::worktree`): when the answer is
  lost and the link is cut, it waits up to 60 s for the daemon to dial again with a new `boot_id`
  (`TaskBook::take_resend`) and sends the same order (same task id) with a fresh token, once.
  A clone order (`add_url`) is not re-sent: the user adds the URL again (a project that was being
  cloned is gone with the daemon's catalog).
- **New requests** `list_interrupted_tasks` (read) and `restart_task {daemon, task}` (write,
  `may_drive`); replies `interrupted_tasks` and `ok`; `not_found` for a task not interrupted.
  `InterruptedTask {daemon, task, project, dir}` has no token. No protocol bump (client API only).
- **Hand-over notes closed**: a location's note is forgotten when its last session ends or its
  create fails with the location empty (`forget_vacant`), and for every task a restart interrupted
  (M6 follow-ups "forget on session end" and "a restarted daemon").
- **Per-project state files**: `projects/*.json` are deleted with `projects.json` and `settings.json`
  (`stateless::retire`).
- **T073 on kind covers the running path** (kill the daemon container, list, Restart). The
  setup-phase path is in-process (`ws_stateless_restart`): a restart in the middle of an order cannot
  be timed on a cluster with the fake GitHub as it is.

## Files beyond the task lines

`orchestrator/mod.rs` (`Shared::handovers`, `Shared::tasks`), `orchestrator/link.rs`,
`orchestrator/ws.rs`, `orchestrator/directory.rs`, `client_api/messages.rs`, `client_api/classify.rs`,
`packages/protocol/src/{api,mock,real}`, `packages/protocol/schema` and `src/generated`,
`apps/client/src/features/settings/{InterruptedTasks,DaemonSettingsSection}.tsx`, the en/pl
catalogs, `contracts/client-api.md`, `docs/user-guide/daemon-configuration.md`.

## Files of the CI fix (PR #2273, after reviews A and B round 1)

`stateless.rs` (`due` needs step 1 and step 2), `orchestrator/task_book.rs` (`interrupted_again`
clears `restarted`, review A F1), `crates/micold-e2e/tests/tokens/support.rs` (`cloned_project` asks the
daemon, not the view), `apps/client/e2e/stack/{idle,stack}.spec.ts`, `scripts/local-stack-session-probe.sh`,
`scripts/tests/local-stack-session-probe.test.sh` and `docs/development/kube-e2e.md` (a stateless
daemon does not resume a session after its restart), `specs/2126-orchestrator-github-tokens/{autopilot,tdd/cycle-log}.md`.

`orchestrator/{link,directory,mod,task_book}.rs`, `tests/orchestrator/ws_stateless_restart.rs`, `apps/client/e2e/stack/{idle,stack}.spec.ts`, `docs/user-guide/daemon-configuration.md` (part 4).
