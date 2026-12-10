---

description: "Task list for the per-project issue tracker (#2341)"
---

# Tasks: Per-project issue tracker

**Input**: Design documents from `specs/2341-per-project-issue-tracker/` (plan.md, spec.md,
research.md, data-model.md, contracts/, quickstart.md)

**Tests**: Per Constitution Principle I, test tasks are mandatory and come first in each phase:
write them, see them fail for the right reason, then implement. Only the external GitHub and Jira
APIs are faked (`micold-fake-github`, its new Jira routes); no fake stands in for the orchestrator
or a daemon in a real-path test.

**Documentation**: Per Constitution Principle VII, each user-facing phase updates `docs/user-guide/`
in the same change (FR-017).

**Organization**: US1 is large (it spans storage, reads, work orders and UI), so it is split into
phases along its acceptance scenarios; each phase is observable on its own (see *Milestones*).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1, US2, US3 of spec.md

---

## Phase 1: Setup (shared infrastructure)

- [ ] T001 Add migration `0015_issue_tracker.sql` in both `crates/micold-daemon/migrations/sqlite/` and `crates/micold-daemon/migrations/postgres/`: nullable JSON text column `project_registry.issue_tracker` (NULL = "not set yet", research R6) and table `tracker_reports (tenant, daemon_id, project_id, github_issues_on BOOLEAN NOT NULL, jira_on BOOLEAN NOT NULL, PRIMARY KEY (tenant, daemon_id, project_id))`; extend `crates/micold-daemon/tests/orchestrator/store_migrations.rs` so both dialects apply 0015

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: the core types every later phase reads and writes.

- [X] T002 [P] Write failing core tests in `crates/micold-core/tests/project_tracker.rs` (new): `ProjectTracker::check` (`kind = Jira` with a blank or whitespace site, key or email → `TrackerProblem::MissingJiraField(<field>)` naming the first missing one; `github.repository` on another host than the remote → `TrackerProblem::OtherHost`; blank text treated as not entered); `GithubRepo::parse_entry` (`owner/name`, HTTPS URL, SSH URL, trailing `.git` all → one repository; other host and junk such as `not a repo` refused with the reason); serde of `ProjectTracker` matching contracts/client-api.md (`{"kind":"jira","github":{"repository":null},"origin":"user","notice":null,"noticeDismissed":false}`, camelCase; `noticeDismissed` defaults to `false` when absent)
- [X] T003 [P] Add to `crates/micold-core/src/project_registry.rs`: `ProjectTracker { kind, github, origin, notice, notice_dismissed }`, `TrackerKind { GithubIssues, Jira, None }` (exactly one value, FR-001: a two-tracker state is not representable), `TrackerOrigin { Default, Migrated, User }`, `TrackerNotice { GithubIssuesTurnedOff }`, `GithubIssuesLink { repository: Option<GithubRepo> }`, `TrackerProblem`, `ProjectEntry.tracker: Option<ProjectTracker>` (`None` = not set yet) and the pure `ProjectTracker::check(&self, jira: Option<&ProjectJira>, remote_host: Option<&str>) -> Result<(), TrackerProblem>`; all wire types derive `schemars::JsonSchema`
- [X] T004 [P] Add `GithubRepo::parse_entry` in `crates/micold-core/src/github.rs`, reusing `GithubRepo::from_remote_url` for the URL forms (research R7)

**Checkpoint**: `mise run test-core` passes T002.

---

## Phase 3: User Story 1, part A: the setting is stored and saved per project (Priority: P1) 🎯 MVP

**Goal**: a project's tracker, Jira connection and Jira API token are saved once per project
through the client API, held by the orchestrator only, and isolated from every other project
(US1 scenarios 5 and 6 at the storage layer; FR-001 to FR-006, FR-014 to FR-016). No UI yet.

**Independent Test**: over the client API, save project A as *Jira* with a token and project B as
*GitHub issues*; `ListProjects` shows each setting and `jiraTokenSaved`, never a token value; B is
unchanged by A's save; deleting A removes `<data_dir>/jira-tokens/<A>`.

### Tests (write first, see them fail)

- [ ] T005 [P] [US1] Write `crates/micold-daemon/tests/orchestrator/ws_project_tracker.rs` (new, registered in the orchestrator test target): `UpdateProject { patch: { tracker, jira } }` saves both whole and stores `origin = user` and no notice whatever the client sent; refusals store nothing and return `invalid_input` with `missing_jira_field:<site|projectKey|email>`, `bad_repository` or `other_host`, and `forbidden` for a non-Owner (FR-016); a second project's tracker, connection and token are unchanged by the first's save (FR-014); switching *Jira* → *None* keeps the Jira connection and token (FR-015); `SetProjectJiraToken` returns `saved` only and `ListProjects` shows `jiraTokenSaved: true` with no value anywhere in the reply (FR-006); `null` clears it; `DismissTrackerNotice` is idempotent; `delete_project` removes the token file and names it in its credential list; a project registered or created by the step 1 migration import in this milestone keeps `tracker = NULL` (today's per-daemon path; origin `default` on registration ships with the *Issue tracker* group); a non-Owner signed-in user reads the choice and the non-secret fields in `ListProjects` (FR-016); two concurrent `UpdateProject` saves of two different projects both stick, and two of the same project leave one save whole, never a mix (edge case)
- [ ] T006 [P] [US1] Write the kind e2e `crates/micold-e2e/tests/tokens/issue_tracker.rs` (new, `mod issue_tracker;` in `crates/micold-e2e/tests/tokens/main.rs`): save a tracker and a Jira token for one project over the client API on the real stack, read them back with `ListProjects`, assert the other project is unchanged, scan the orchestrator log for the token value with `micold_e2e::secret_scan`, delete the project and assert the token file is gone
- [ ] T007 [P] [US1] Write `crates/micold-daemon/src/orchestrator/jira_tokens.rs` unit tests: file mode 0600, dir 0700, `saved`/`set`/`clear`/`read`, `Debug` of the value redacted

### Implementation

- [ ] T008 [US1] Implement `JiraTokenStore` in `crates/micold-daemon/src/orchestrator/jira_tokens.rs` (new): `<data_dir>/jira-tokens/<project-id>` written with `micold_core::owner_only::write`, value `SecretToken`; "saved" is the file's existence (research R2)
- [ ] T009 [US1] Read and write the `issue_tracker` column in `crates/micold-daemon/src/orchestrator/db/projects.rs` (one statement with the `jira` column, so the later save wins whole); new projects, registered or imported, keep `issue_tracker = NULL`; `delete_project` removes the Jira token file and lists it among the project's credentials
- [ ] T010 [US1] Extend `crates/micold-core/src/client_api/messages.rs`: `RegistryProject.tracker: Option<ProjectTracker>`, `RegistryProject.jira_token_saved: bool`, `ProjectPatch.tracker: Option<ProjectTracker>`, new `ClientMsg::SetProjectJiraToken { identity, token: Option<SecretText> }` and `ClientMsg::DismissTrackerNotice { identity }`; update `crates/micold-core/tests/client_api_schema.rs` and `schema_hash.rs`
- [ ] T011 [US1] Handle the new and extended messages in `crates/micold-daemon/src/orchestrator/ws.rs` and `crates/micold-daemon/src/orchestrator/projects.rs` behind `may_write_settings`: validate with `ProjectTracker::check` against the project remote's host, force `origin = User` and clear the notice on save, map `TrackerProblem` to the refusal codes of contracts/client-api.md
- [ ] T012 [US1] Run `mise run api-types` to regenerate `packages/protocol/src/generated/client-api.ts`; add wrappers for `SetProjectJiraToken` and `DismissTrackerNotice` in `packages/protocol/src/api.ts` and their mock answers in `packages/protocol/src/mock/index.ts`

**Checkpoint**: T005 to T007 pass; the kind e2e `issue_tracker` passes.

---

## Phase 4: User Story 1, part B: issue lists follow the project's tracker (Priority: P1)

**Goal**: the web client's issue and ticket lists come from the project's tracker only (US1
scenarios 1 to 4; FR-003, FR-005, FR-010, FR-011 for the orchestrator's reads).

**Independent Test**: on the kind stack with fake GitHub and fake Jira, a *Jira* project's
`ListTickets` lists the fake Jira project's tickets read with the project's token, its `ListIssues`
is refused `tracker_other`; a *GitHub issues* project with repository `owner/other` lists
`owner/other`'s issues; a *None* project is refused `tracker_none` and no request reaches either
fake.

### Tests (write first, see them fail)

- [ ] T013 [P] [US1] Add the Jira search and issue-read routes `jira_reads::JiraCloud::post` calls to the e2e fake server in `crates/micold-e2e/src/fake_jira.rs` (new, served by the `micold-fake-github` binary under `crates/micold-e2e/src/bin/`), with a request counter like the fake GitHub's (research R10)
- [ ] T014 [P] [US1] Extend `crates/micold-daemon/tests/orchestrator/ws_github_api.rs`: `ListIssues` for *GitHub issues* reads the remote, or the override repository with the token `choose_project_token` picks for that repository's owner; *Jira* → `tracker_other`; *None* → `tracker_none`; no remote and no override → `no_github_repository`; a 403/404 on the override → `github_repository_forbidden`; `ReviewStatus` reads issue rows only for *GitHub issues*, pull request rows unchanged; a project with `tracker = NULL` keeps today's path (serving daemon's switch)
- [ ] T015 [P] [US1] Extend `crates/micold-daemon/tests/orchestrator/ws_jira.rs`: `ListTickets` for *Jira* with a saved token is answered by the orchestrator through `micold_core::jira::FakeJiraSource`; *GitHub issues* → `tracker_other`; *None* → `tracker_none`; *Jira* with no token is relayed as `TicketList` to the serving daemon (no daemon announces `issue-tracker/1` before Phase 5)
- [ ] T016 [P] [US1] Extend `crates/micold-e2e/tests/tokens/issue_tracker.rs`: two projects on one daemon, one *Jira* and one *GitHub issues* with an override, each lists only its own tracker's items from the fakes (SC-001 at the API); a *None* project makes no request to either fake
- [ ] T017 [P] [US1] Extend `apps/client/tests/projects/issues.test.tsx` and `apps/client/tests/projects/tickets.test.tsx`: the pickers show the text for `tracker_none`, `tracker_other`, `no_github_repository`, `github_repository_forbidden` (reachable only for a project whose tracker is set, which no user can do before the *Issue tracker* group ships)

### Implementation

- [ ] T018 [US1] Add the test-only Jira base override `MICOLD_JIRA_API_URL` in `crates/micold-daemon/src/jira_reads.rs`, read like `github_api::API_URL_ENV`, and wire the fake's URL into the kind stack's orchestrator in `crates/micold-e2e/src/cluster.rs`
- [ ] T019 [US1] Implement `crates/micold-daemon/src/orchestrator/jira_api.rs` (new), mirroring `github_api::answer`: reads the project's tickets through `jira_reads::JiraCloud` with the `JiraTokenStore` value; the token never appears in a reply, log or error (FR-006)
- [ ] T020 [US1] In `crates/micold-daemon/src/orchestrator/directory.rs`, resolve the effective tracker once per request (registry `tracker`, else the serving daemon's `DaemonSettings` switches) and route `issues()`, `tickets()` and `review_status()`'s issue rows by it, with the refusal codes of contracts/client-api.md
- [ ] T021 [US1] In `crates/micold-daemon/src/orchestrator/github_api.rs`, pass `issues = kind == GithubIssues` and make `source_of` read the override repository for issue asks only (pull requests keep the remote)
- [ ] T022 [US1] Map the four new codes in `apps/client/src/features/session/errors.ts`, `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json` (research R9)

**Checkpoint**: T014 to T017 pass; the kind e2e `issue_tracker` passes.

---

## Phase 5: User Story 3, part A: daemon tools follow the project's tracker (Priority: P2)

**Goal**: a daemon learns the project's tracker with each work order, and its MCP tools and prompt
facts follow it (US3 scenario 3, US1 scenario 6 for daemon reads; FR-010, FR-013 fallback). This
comes before US2 because migration step 3 runs only with daemons that announce `issue-tracker/1`.

**Independent Test**: on the kind stack, an agent's MCP `create_worktree` with `github_issue` in a
*Jira* project is refused with a reason naming the project's *Issue tracker* setting.

### Tests (write first, see them fail)

- [ ] T023 [P] [US3] Extend `crates/micold-core/tests/project_tracker.rs`: `WorkOrder.tracker` round trip, absent when `None` (old readers unaffected); update `crates/micold-core/tests/schema_hash.rs`
- [ ] T024 [P] [US3] Extend `crates/micold-daemon/tests/orchestrator/ws_work_orders.rs`: every order (worktree, session, location) of a project with a set tracker carries `tracker = { kind, githubRepository }` only to a daemon that announced `issue-tracker/1`; absent for an old daemon and for a project with `tracker = NULL`; a project placed on two capable daemons gives both the same tracker from one save (US1 scenario 6, SC-005); an order built before a tracker save keeps the tracker it was built with (edge case: creation in flight)
- [ ] T025 [P] [US3] Extend `crates/micold-daemon/tests/orchestrator/ws_jira.rs` and `ws_projects.rs`: *Jira* with no token and a capable serving daemon → the `no_token` code, not relayed (its text names the group from T043 on); an old daemon still gets the relay; `ListProjects` lists placing daemons without `issue-tracker/1` in `trackerLagging`
- [ ] T026 [P] [US3] Extend `crates/micold-daemon/tests/mcp/mcp_create_worktree.rs`: with a held tracker of kind *Jira* or *None*, `create_worktree` with `github_issue` returns the refusal text of contracts/work-order.md; with *GitHub issues* and a `github_repository`, it reads that repository; with no held tracker it follows the daemon's own `github_issues_enabled`
- [ ] T027 [P] [US3] Extend `crates/micold-e2e/tests/tokens/issue_tracker.rs`: MCP `create_worktree` with `github_issue` in a *Jira* project is refused, naming the project's tracker setting

### Implementation

- [ ] T028 [US3] Add `CAP_ISSUE_TRACKER = "issue-tracker/1"`, `OrderTracker { kind: TrackerKind, github_repository: Option<GithubRepo> }` and `WorkOrder.tracker: Option<OrderTracker>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`) in `crates/micold-core/src/work_order.rs`; bump `PROTOCOL_VERSION` in `crates/micold-core/src/protocol/version.rs` (`MIN_COMPATIBLE_PROTOCOL_VERSION` stays)
- [ ] T029 [US3] In `crates/micold-daemon/src/orchestrator/directory.rs`, set `tracker` when building orders for a capable daemon, gate the `TicketList` relay on the serving daemon lacking the capability, and fill `RegistryProject.tracker_lagging` (new field in `crates/micold-core/src/client_api/messages.rs`; rerun `mise run api-types`)
- [ ] T030 [US3] Announce `issue-tracker/1` in the daemon's `LinkAnnouncement.capabilities`; hold the order's `OrderTracker` with the task in memory in `crates/micold-daemon/src/work_orders.rs` and drop it on `EndTask` (never written to disk)
- [ ] T031 [US3] Make `crates/micold-daemon/src/mcp/tools.rs` (create-from-issue) and `crates/micold-daemon/src/ops.rs::prompt_facts` follow the held tracker, falling back to the daemon's own switches when none is held (FR-013)

**Checkpoint**: T023 to T027 pass.

---

## Phase 6: User Story 1, part C: the *Issue tracker* group and *New worktree* (Priority: P1)

**Goal**: a user picks the tracker, fills its fields and saves it from the project's card, and *New
worktree* offers only that tracker's source (US1 independent test, scenarios 1 to 6 end to end; US3
scenario 2; FR-007, FR-009, FR-011, FR-017). New projects get a tracker of origin `default` from
here on, and the refusal texts name the group, because the group now exists.

**Independent Test**: the spec's US1 independent test in the browser: project A *Jira*, project B
*GitHub issues*; A's *New worktree* offers only *From a Jira ticket*, B's only *From a GitHub issue*.

### Tests (write first, see them fail)

- [ ] T032 [P] [US1] Write `apps/client/tests/settings/issueTracker.test.tsx` (new): the choice shows only the chosen tracker's fields (Jira site, key, email, base URL; GitHub repository); save sends `UpdateProject` with `tracker` and `jira`; a refusal shows its reason in the group; the token field clears after save and shows *saved*, with a *Replace* action for a saved token (edge case: token refused by Jira); `trackerLagging` daemons are listed as too old; the choice is reachable by keyboard and has an accessible label
- [ ] T033 [P] [US1] Extend `apps/client/tests/projects/projects.test.tsx`: `NewWorktreeDialog` offers *From a GitHub issue* only for `tracker.kind = githubIssues`, *From a Jira ticket* only for `jira`, neither for `none`, and today's sources for `tracker = null`
- [ ] T034 [P] [US1] Write the Playwright stack spec `apps/client/e2e/stack/issue-tracker.spec.ts` (new; Chromium, Firefox, WebKit): the US1 independent test on the real stack
- [ ] T035 [P] [US1] Add the *Issue tracker* group to the 300 px geometry gate in `apps/client/e2e/settings-project-card.spec.ts` (pattern of `settings-allowlist.spec.ts`): its fields stack in one column in three browsers
- [ ] T036 [P] [US1] Extend `crates/micold-daemon/tests/orchestrator/ws_project_tracker.rs`: a project registered outside a migration gets origin `default` (*GitHub issues* for a GitHub repository, else *None*); a project created by the step 1 migration import still gets `NULL` (research R6)
- [ ] T037 [P] [US1] Extend `apps/client/tests/projects/issues.test.tsx`, `apps/client/tests/projects/tickets.test.tsx` and `crates/micold-daemon/tests/orchestrator/ws_jira.rs`: the reworded `not_connected`/`no_token` and the token-refused reason (Jira rejected the saved token) name the project's *Issue tracker* group (FR-011)

### Implementation

- [ ] T038 [US1] Build `apps/client/src/features/settings/IssueTrackerGroup.tsx` (new) from `components/SegmentedChoice.tsx`, `SecretInput.tsx`, `SettingsCard.tsx` and `useGroupSave`, moving the Jira fields out of `ProjectSettingsEditor.tsx` rather than copying them; strings in `apps/client/src/i18n/en.json` and `pl.json`
- [ ] T039 [US1] Add the `trackerLagging` list ("too old to follow this setting") to `apps/client/src/features/settings/IssueTrackerGroup.tsx`; strings in `apps/client/src/i18n/en.json` and `pl.json`
- [ ] T040 [US1] Replace the *Jira* group with *Issue tracker* in `apps/client/src/features/settings/ProjectCard.tsx`
- [ ] T041 [US1] Gate the sources in `apps/client/src/features/projects/NewWorktreeDialog.tsx` on `project.tracker.kind` (FR-009), with `IssuePicker.tsx` and `TicketPicker.tsx` unchanged in their reads
- [ ] T042 [US1] Set origin `default` on registration in `crates/micold-daemon/src/orchestrator/projects.rs` (*GitHub issues* when the repository is on GitHub, else *None*); the step 1 import keeps `NULL` (research R6)
- [ ] T043 [US1] Reword `not_connected`/`no_token` and the token-refused text to name the project's *Issue tracker* group in `apps/client/src/features/session/errors.ts`, `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`, `crates/micold-daemon/src/orchestrator/jira_api.rs`, `crates/micold-daemon/src/github_reads.rs` and `crates/micold-daemon/src/jira_reads.rs` (research R9)
- [ ] T044 [US1] Update `docs/user-guide/orchestrator-mode.md` *Projects and their tokens*: the orchestrator holds each project's issue tracker setting and Jira API token (an owner-only file, never handed to a daemon), and deleting a project removes it
- [ ] T045 [US1] Update `docs/user-guide/web-client.md` troubleshooting: each new refusal reason and the project setting it names
- [ ] T046 [US3] Update `docs/user-guide/agent-tools.md`: `create_worktree` from an issue follows the project's tracker, and its refusal names the project's *Issue tracker* setting
- [ ] T047 [US1] Update `docs/user-guide/web-client.md` *Projects* (the *Issue tracker* group replaces the *Jira* group; the token is entered once per project) and *New worktree* (sources follow the project's tracker)

**Checkpoint**: T032 to T037 pass; T034 and T035 in three browsers.

---

## Phase 7: User Story 2: existing setups keep working after the upgrade (Priority: P1)

**Goal**: migration step 3 takes each daemon's switches and Jira tokens into its projects' settings,
order-independently and idempotently (US2 scenarios 1 to 8; FR-012, FR-013).

**Independent Test**: on the kind stack, a daemon started from an old-format data dir with *Jira* on,
a project with a Jira connection and saved token, and *GitHub issues* on links to the orchestrator;
the project shows *Jira* with the same connection, `jiraTokenSaved`, and the *GitHub issues turned
off* notice; `<data_dir>/jira/<project>` is gone on the daemon; a relink changes nothing.

### Tests (write first, see them fail)

- [ ] T048 [P] [US2] Write `crates/micold-core/tests/tracker_migration.rs` (new): `tracker_from_reports` for every combination of switches, Jira connection and GitHub remote; kind and notice identical for every permutation of a report set; apply-by-origin: `NULL`/`default` take the result whole (higher or lower), `migrated` only rises (*None* < *GitHub issues* < *Jira*) and gains the notice whenever the result carries it and `notice_dismissed` is false, `user` never changes; a dismissed notice is never set again
- [ ] T049 [P] [US2] Extend `crates/micold-daemon/tests/orchestrator/ws_migration.rs` with step 3: US2 scenarios 1 to 8; a cut at each step resumes (as `a_cut_at_each_step_resumes`); two daemons with different switches in both orders end with the same kind and notice; daemon A without a token before daemon B with one ends with B's token, and A's token file is kept until its project is in `credential_held`; a pre-registered `default` project is lowered to *None* by a daemon with both switches off; a format 3 upload carrying a GitHub token, or a step 1/2 upload carrying switches, is refused
- [ ] T050 [P] [US2] Extend `crates/micold-e2e/tests/tokens/issue_tracker.rs`: an old-format daemon data dir links, the project gets *Jira* with the same connection, the token is held by the orchestrator and deleted on the daemon after `MigrationConfirmed`; restarting both changes nothing
- [ ] T051 [P] [US2] Extend `apps/client/tests/settings/issueTracker.test.tsx`: a project with `notice = githubIssuesTurnedOff` shows the notice once in its *Issue tracker* group; *Dismiss* sends `DismissTrackerNotice` and hides it

### Implementation

- [ ] T052 [US2] In `crates/micold-core/src/migration.rs` add `CAP_MIGRATION_3`, `FORMAT_3`, the format 3 `MigrationUpload` fields `github_issues_on: Option<bool>`, `jira_on: Option<bool>`, `UploadedProject.jira_token: Option<SecretToken>` (format 3 only), `MigrationAck.credential_held: Vec<String>` (`#[serde(default)]`), and the pure `tracker_from_reports` plus its apply-by-origin function; update `crates/micold-core/tests/schema_hash.rs` for the changed migration types
- [ ] T053 [US2] Implement `crates/micold-daemon/src/orchestrator/db/tracker_reports.rs` (new): upsert one row per (tenant, daemon, project), list a project's rows, for SQLite and PostgreSQL
- [ ] T054 [US2] Drive step 3 in `crates/micold-daemon/src/orchestrator/migrate_daemon.rs` after step 2, for daemons announcing `migration/3` and `issue-tracker/1`: one transaction per upload (upsert reports, apply the rule to every project's rows, write a missing Jira token through `JiraTokenStore`), ack with `credential_held`, record the step in `SqlMigrationStore` as steps 1 and 2 (contracts/migration.md)
- [ ] T055 [US2] In `crates/micold-daemon/src/migration_files.rs`, announce `migration/3`, keep `migration-3.pending`/`migration-3.confirmed` beside the step 1 and 2 markers, upload the two switches and each non-blank `<data_dir>/jira/<project>` token, and on `MigrationConfirmed` delete only the token files of `credential_held`
- [ ] T056 [US2] Update `docs/user-guide/orchestrator-mode.md` (migration step 3: how each project's tracker is chosen, the one-time notice, the fallback while a project is not migrated) and `docs/user-guide/daemon-configuration.md` *Tokens a daemon is handed* (the Jira API token moves to the orchestrator and is deleted on the daemon)
- [ ] T057 [US2] Show the notice with *Dismiss* in `apps/client/src/features/settings/IssueTrackerGroup.tsx`, reusing the notice pattern of `DaemonConnections.tsx`/`HeldTokens.tsx`; strings in `apps/client/src/i18n/en.json` and `pl.json`

**Checkpoint**: T048 to T051 pass.

---

## Phase 8: User Story 3, part B: no tracker switches at daemon level (Priority: P2)

**Goal**: *Integrations* of a daemon that follows the project setting has no *GitHub issues* or
*Jira* switch and no Jira token fields (US3 scenario 1; FR-008).

**Independent Test**: open Settings; *Integrations* of a capable daemon has no *GitHub issues*
switch, no *Jira* switch and no Jira token field, while *Pull request status* and *Branch type from
issue label* remain; an old daemon still shows them with a note.

### Tests (write first, see them fail)

- [ ] T058 [P] [US3] Extend `apps/client/tests/settings/daemons.test.tsx`: for a daemon whose `DaemonDetail.capabilities` includes `issue-tracker/1`, no *GitHub issues* switch, no *Jira* switch, no `JiraTokens`; *Pull request status* and the label mapping stay; a daemon without it shows them with the too-old note
- [ ] T059 [P] [US3] Extend `apps/client/e2e/stack/issue-tracker.spec.ts`: US3 independent test on the real stack in three browsers

### Implementation

- [ ] T060 [US3] Hide the two switches and `JiraTokens` in `apps/client/src/features/settings/DaemonSettingsSection.tsx` (and its section index entry) for capable daemons; add the too-old note for the others, strings in `apps/client/src/i18n/en.json` and `pl.json`
- [ ] T061 [US3] Update `docs/user-guide/web-client.md` *Settings* (remove the switches and Jira tokens as current, about :876 to :884) and `docs/user-guide/daemon-configuration.md` (the switches and Jira tokens apply to local mode and old daemons only)

**Checkpoint**: T058 and T059 pass.

---

## Phase 9: Polish and cross-cutting concerns

> Docs and checks only; done by the close unit in the close PR (no milestone).

- [ ] T062 [P] Read the four user-guide pages (`web-client.md`, `agent-tools.md`, `orchestrator-mode.md`, `daemon-configuration.md`) together; no page describes the daemon switches as current for a linked daemon (FR-017)
- [ ] T063 Run quickstart.md §B by hand (visual pass, keyboard, screen-reader naming, phone width) and record the result in `specs/2341-per-project-issue-tracker/quickstart.md`
- [ ] T064 Run `mise run gate` on the final tree

---

## Dependencies & Execution Order

- **Setup (T001)** → **Foundational (T002–T004)** → Phase 3.
- **Phase 3** (storage, API) → **Phase 4** (reads use the stored setting and token).
- **Phase 4** → **Phase 5** (relay gating builds on Phase 4's routing).
- **Phase 5** → **Phase 6** (the group lists `trackerLagging` from Phase 5).
- **Phase 6** → **Phase 7** (step 3 needs `issue-tracker/1` from Phase 5, and the notice it sets is
  shown in the group from Phase 6).
- **Phase 7** → **Phase 8** (the switches go only once every project can be migrated and set in its
  own group, FR-013).
- Within a phase: tests first and failing, then implementation in the listed order.

## Parallel Example: Phase 3

```text
Task: T005 ws_project_tracker.rs
Task: T006 tests/tokens/issue_tracker.rs
Task: T007 jira_tokens.rs unit tests
```

## Implementation Strategy

MVP = Phases 1 to 3: the setting exists per project and is saved over the API. Until Phase 6 ships
the *Issue tracker* group, every project keeps `tracker = NULL` (new registrations included), so
users keep today's per-daemon behavior and no text names a group that is not there yet; the new
paths of Phases 3 to 5 are reachable only through the client API in tests. Phase 6 turns the
setting on for users (group, origin `default` on registration, texts naming the group, user guide),
Phase 7 migrates existing projects into it, and Phase 8 removes the daemon switches.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

M1 to M3 change no behavior a user can reach (every project stays `tracker = NULL` until M4), so
their PRs carry the `docs-not-needed` label; the user guide changes with M4, M5 and M6.

### M1 — Per-project tracker setting and Jira token over the API 🎯 MVP

- **Tasks**: T001–T012
- **Deliverable**: over the client API, a project's tracker, Jira connection and Jira API token are saved once per project on the orchestrator, read back without the token value, isolated from other projects, and removed with the project.
- **Satisfies**: US1 scenarios 5 and 6 (storage); FR-001, FR-002, FR-003 (repository stored and validated), FR-004, FR-005, FR-006, FR-014, FR-015, FR-016; SC-004
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_project_tracker`; `MICOLD_E2E_SUITES=tokens mise run e2e-kind` (`issue_tracker`)
- **Depends on**: —
- **Tier**: full

### M2 — Issue and ticket lists follow the project's tracker

- **Tasks**: T013–T022
- **Deliverable**: for a project whose tracker is set, issue and ticket lists come only from that tracker (override repository, orchestrator Jira reads with the project's token), with the new refusal codes; a project with no tracker set behaves as today.
- **Satisfies**: US1 scenarios 1–4 (API); FR-003, FR-005, FR-010, FR-011 (codes)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_github_api ws_jira`; `mise run client-test`; `MICOLD_E2E_SUITES=tokens mise run e2e-kind` (`issue_tracker`)
- **Depends on**: M1
- **Tier**: full

### M3 — Daemons follow the project's tracker in work orders

- **Tasks**: T023–T031
- **Deliverable**: a daemon gets the project's tracker with each work order, and an agent's MCP `create_worktree` from an issue is refused for a project set to another tracker, naming the project's setting.
- **Satisfies**: US3 scenario 3, US1 scenario 6 (daemon reads); FR-010, FR-013 (fallback)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_work_orders ws_jira`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_create_worktree`; `MICOLD_E2E_SUITES=tokens mise run e2e-kind` (`issue_tracker`)
- **Depends on**: M2
- **Tier**: full

### M4 — The *Issue tracker* group and *New worktree* gating

- **Tasks**: T032–T047
- **Deliverable**: in the web client, a user sets a project's tracker from its card alone, *New worktree* offers only that tracker's source, new projects get a default tracker, and refusals name the group.
- **Satisfies**: US1 independent test and scenarios 1–6 end to end, US3 scenario 2; FR-007, FR-009, FR-011, FR-017; SC-001, SC-002
- **Verify**: `mise run client-test`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_project_tracker ws_jira`; `mise run client-e2e-stack` (`e2e/stack/issue-tracker.spec.ts` on Chromium, Firefox, WebKit)
- **Depends on**: M3
- **Tier**: full

### M5 — Migration step 3

- **Tasks**: T048–T057
- **Deliverable**: an upgraded daemon linking to the orchestrator has its switches and Jira tokens taken into its projects' tracker settings, in any order of daemons, once, and a project that lost GitHub issues shows a one-time notice.
- **Satisfies**: US2 scenarios 1–8; FR-012, FR-013; SC-003
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_migration`; `mise run client-test`; `MICOLD_E2E_SUITES=tokens mise run e2e-kind` (`issue_tracker`)
- **Depends on**: M4
- **Tier**: full

### M6 — No tracker switches at daemon level

- **Tasks**: T058–T061
- **Deliverable**: *Integrations* of a daemon that follows the project setting shows no *GitHub issues* or *Jira* switch and no Jira token field.
- **Satisfies**: US3 scenario 1; FR-008, FR-017
- **Verify**: `mise run client-test` (`settings/daemons.test.tsx`); `mise run client-e2e-stack` (`issue-tracker.spec.ts`)
- **Depends on**: M5
- **Tier**: light

T062–T064 (Polish, docs and checks only) are left to the close unit.
