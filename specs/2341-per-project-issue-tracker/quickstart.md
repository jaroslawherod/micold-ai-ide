# Quickstart: validating the per-project issue tracker (#2341)

Run with `mise run <task>`; a first run in a worktree needs `mise trust`.

## A. Automated

| What | Command | Expect |
|---|---|---|
| Core rules (tracker check, repository parse, `tracker_from_reports`) | `mise run test-core` | green |
| Orchestrator and daemon integration (`tests/orchestrator/ws_project_tracker.rs`, `ws_migration.rs` step 3, `ws_jira.rs`, `ws_work_orders.rs`) | `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator <name>` | green |
| Client (Issue tracker group, New worktree gating, Integrations without switches) | `mise run client-test` | green |
| Real stack in three browsers | `mise run client-e2e-stack` | `e2e/stack/issue-tracker.spec.ts` green on Chromium, Firefox, WebKit |
| Real path across processes (orchestrator, daemon, fake GitHub and Jira) | `MICOLD_E2E_SUITES=tokens mise run e2e-kind` | `tests/tokens/issue_tracker.rs` green |
| Everything CI runs | `mise run gate` | green |

## B. By hand (stack from `mise run client-e2e-stack`'s setup, or a kind stack)

1. Two projects on one daemon. Settings → project A → *Issue tracker*: *Jira*, fill site, key,
   email, paste a token, save. The token field clears and shows *saved*. Project B: *GitHub
   issues*, save. *New worktree* in A offers only *From a Jira ticket*; in B only *From a GitHub
   issue* (SC-001, US1 scenarios 4, 5).
2. Set B's repository to `owner/other.git`; its issue picker lists `owner/other`'s open issues
   (US1 scenario 3). Enter `not a repo`: the group shows the reason, nothing is saved.
3. Set A to *None*: *New worktree* offers no issue source; the browser's network panel shows no
   Jira or GitHub issue request (US1 scenario 1).
4. Settings → daemon → *Integrations*: no *GitHub issues* switch, no *Jira* switch, no Jira token
   field; *Pull request status* and *Branch type from issue label* remain (FR-008).
5. Migration: start an old-format daemon data dir with *Jira* on, a Jira connection and token for a
   project, and *GitHub issues* on; link it to the upgraded orchestrator. The project shows *Jira*
   with the same connection and *token saved*, and a one-time notice that GitHub issues were turned
   off (US2 scenarios 1, 8). `<data_dir>/jira/<project>` is gone after confirmation. Restart both:
   nothing changes (US2 scenario 5).
6. Narrow the browser to phone width: the group's fields stack in one column; Tab reaches the
   tracker choice and a screen reader names it.
7. Delete a project with a saved Jira token: the confirmation lists the Jira API token; afterwards
   `<orchestrator data_dir>/jira-tokens/<project-id>` is gone.
