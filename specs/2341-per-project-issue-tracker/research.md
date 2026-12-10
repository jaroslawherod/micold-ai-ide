# Research: Per-project issue tracker (#2341)

Each decision records what was chosen, why, and what was rejected. Paths are this workspace's;
"new" marks what does not exist yet.

## R1: Where the tracker setting lives

- **Decision**: a new JSON column `issue_tracker` on the orchestrator's `project_registry` table
  (migration `0015_issue_tracker.sql`, new, in both `crates/micold-daemon/migrations/sqlite` and
  `.../postgres`), mapped to a new field `ProjectEntry.tracker: Option<ProjectTracker>`
  (`crates/micold-core/src/project_registry.rs`). The Jira connection stays in the existing
  `ProjectEntry.jira: Option<ProjectJira>` column.
- **Rationale**: the spec's assumption names the registry as the home of per-project settings; the
  Jira connection already lives there (#2126 M8), so FR-004 adds only the token. One JSON column
  written by one `UPDATE` makes "the later save wins whole" (edge case: two windows) hold without
  locking. `None` means "not set yet" and is what the migration (FR-012) fills.
- **Rejected**: a column per field (`tracker_kind`, `github_repository`, ...): more migration
  surface and a save could mix two windows' values. Keeping it in the daemon's `settings.json`
  keyed by project path: that is what FR-002 removes, and a project on two daemons would hold it
  twice.

## R2: Where the Jira API token lives (FR-005, D1)

- **Decision**: an owner-only file `<orchestrator data_dir>/jira-tokens/<project-id>` (0600, dir
  0700), written with `micold_core::owner_only::write`, value held as `SecretToken`
  (`crates/micold-core/src/scoped_credential`). The registry stores no value; "saved" is the file's
  existence. A new `JiraTokenStore` (new, `crates/micold-daemon/src/orchestrator/jira_tokens.rs`)
  beside `tokens.rs`'s `TokenService`.
- **Rationale**: the same split #2126 D1 made for GitHub tokens (values in files, metadata in SQL),
  so backups, `delete_project`'s credential removal and the network deployment work the same way.
- **Rejected**: storing the token in the SQL row (a database dump would then carry secrets, unlike
  every other token). Copying it to every placing daemon (D1 of clarify: rejected by FR-005).

## R3: Who reads Jira for the web client (FR-005, FR-010)

- **Decision**: the orchestrator reads Jira itself for the web client's ticket list, with the
  project's token, through the daemon crate's existing `jira_reads::JiraCloud` (`ureq`), as
  `orchestrator/github_api.rs` does for GitHub (#2126 D3). A new `orchestrator/jira_api.rs` (new)
  mirrors `github_api::answer`. While the project holds no Jira credential, the orchestrator relays
  `ClientMsg::TicketList` only to a daemon without `issue-tracker/1` (an old daemon still holding
  its own token and switch, FR-013); a capable daemon is never asked, and the read is refused
  `no_token` naming the project's *Issue tracker* group (FR-011).
- **Rationale**: no daemon work needs the Jira token once the orchestrator reads (creating a
  worktree from a ticket carries the key and title in `WorkOrder.issue`, no Jira read), so the
  token never leaves the orchestrator, which is the strictest reading of FR-005. The test fake
  `micold_core::jira::FakeJiraSource` already exists for injection.
- **Rejected**: handing the token in each work order like `HandedToken` (FR-005 allows it, but it
  adds a lease and a per-task socket for no read the daemon does).

## R4: How a daemon learns the project's tracker (FR-010, FR-013)

- **Decision**: a new capability `issue-tracker/1` (`CAP_ISSUE_TRACKER`, new, in
  `crates/micold-core/src/work_order.rs`) and a new field `WorkOrder.tracker:
  Option<OrderTracker>` sent only to a daemon that announced it and only once the project's
  tracker is set. The daemon keeps it in memory with the task (as it keeps `HandedToken`), and its
  readers (`mcp/tools.rs` create-from-issue, `ops.rs::prompt_facts`) consult the task's tracker;
  with none held they fall back to the daemon's own switches.
- **Rationale**: daemons are stateless when linked (#2126 M9) and already get project settings with
  work (`WorkOrder.jira`, `work_orders.rs::apply_jira`). "Fall back while no tracker is held" is
  exactly FR-013's "stop following its own switches only once its projects were migrated", and it
  is what an old orchestrator leaves a new daemon with.
- **Rejected**: a separate push message for settings changes: work orders already carry
  per-project settings and a session's MCP tools always run under a task.

## R5: Migration (FR-012, FR-013)

- **Decision**: a third step of the existing exchange, `migration/3` (`CAP_MIGRATION_3`, format 3),
  in `crates/micold-core/src/migration.rs` and `crates/micold-daemon/src/migration_files.rs`
  (markers `migration-3.pending`, `migration-3.confirmed`). The upload carries the daemon's two
  switches and, per project, whether a Jira token is saved and its value. The orchestrator stores
  each daemon's report in a new table `tracker_reports` (migration `0015`), applies the pure rule
  `tracker_from_reports` (new) to every placing daemon's reports, and acks with the projects whose
  Jira credential the project now holds. On `MigrationConfirmed` the daemon deletes those token
  files only.
- **Rationale**: steps 1 and 2 already give idempotency, a retry with the same id and resume after
  a cut (`ws_migration.rs` `a_cut_at_each_step_resumes`). Keeping each daemon's report makes the
  result order-independent (US2 scenarios 6, 7): the rule is a function of the set of reports, not
  of arrival order.
- **Rejected**: folding the switches into step 2 (format 2): daemons that already confirmed step 2
  would never send them. Deciding from the first daemon to link: breaks US2 scenario 6.

## R6: A project created after the upgrade

- **Decision**: a project the migration import creates (step 1) is created with no tracker
  (`NULL`), so step 3's reports decide it (US2 scenario 3 needs *None* for a daemon with both
  switches off). Any other project the registry creates (added by URL, or registered by
  `orchestrator/projects.rs` outside a migration) is created with a tracker of origin `default`:
  *GitHub issues* when its repository is on GitHub, else *None*. The first daemon report replaces
  a `default` setting whole, higher or lower (so a local-mode daemon linking later with both
  switches off still yields *None*, US2 scenario 3); only between report-derived (`migrated`)
  settings does the rule just raise. A user's save fixes it. A project still `NULL` (every placing daemon too old to migrate)
  keeps today's behavior as the fallback: reads follow the switches of the daemon serving the read,
  and its card says no daemon has migrated its tracker yet.
- **Rationale**: matches today's default (`default_github_issues_enabled` is on) without reading a
  daemon setting (FR-002).
- **Rejected**: defaulting every new project to *None*: a user adding a GitHub repository would
  lose the issue picker they have today.

## R7: GitHub repository override (FR-003)

- **Decision**: `GithubIssuesLink.repository: Option<GithubRepo>`, parsed by a new
  `GithubRepo::parse_entry` (new, `crates/micold-core/src/github.rs`) accepting `owner/name`, an
  HTTPS or SSH URL and a trailing `.git` (reusing `GithubRepo::from_remote_url`), refusing a host
  other than the project remote's. `github_api::answer` uses it for issue reads only (`IssueList`,
  the issue read of create-from-issue); pull request reads keep the remote's repository. The token
  is `choose_project_token` with the read repository's owner.
- **Rejected**: free text passed to GitHub: a typo would only show as a GitHub 404.

## R8: Daemon-level UI (FR-008) and old daemons

- **Decision**: the web client hides the *GitHub issues* and *Jira* switches and *Jira tokens* for
  every daemon that announced `issue-tracker/1`; it shows them, with a note, for a daemon that did
  not (too old), since that daemon still follows them. The project card's *Issue tracker* group
  lists placing daemons without the capability ("too old to follow this setting"). The daemon
  capability set is already on the orchestrator (announced over `orchestrator/link.rs`, looked
  up in `orchestrator/directory.rs` as `capabilities.iter().any(...)`).
- **Rationale**: the web client reaches daemons only through the orchestrator, so every daemon it
  shows is linked; a local-mode daemon keeps `settings.json` and its switches with no UI change
  (D2).

## R9: Refusals naming the project setting (FR-011)

- **Decision**: new refusal codes `tracker_none` and `tracker_other` (the project chose no tracker,
  or the other one), `no_github_repository`, `github_repository_forbidden`; `not_connected` and
  `no_token` keep their codes with messages naming the project's *Issue tracker* group.
  `github_disabled` and `jira_disabled` stay only for an old daemon's own switches. Mapped in
  `apps/client/src/features/session/errors.ts` and `apps/client/src/i18n/en.json` / `pl.json`.

## R10: Fake Jira for the real-path tests

- **Decision**: add the Jira routes `jira_reads::JiraCloud::post` calls (search and issue read)
  to the e2e fake server (`crates/micold-e2e/src/fake_github.rs` binary, new module
  `fake_jira.rs`) and a test-only base override `MICOLD_JIRA_API_URL` (new), read like
  `github_api::API_URL_ENV`, so the orchestrator's Jira reads hit the fake.
- **Rejected**: a separate fake binary: the e2e stack already starts `micold-fake-github` and wires
  its URL.
