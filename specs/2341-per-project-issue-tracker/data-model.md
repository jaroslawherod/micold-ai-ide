# Data model: Per-project issue tracker (#2341)

Types are Rust in `crates/micold-core` unless noted; "new" marks what does not exist yet. Wire
types derive `schemars::JsonSchema` so `mise run api-types` regenerates
`packages/protocol/src/generated/client-api.ts` (Principle V).

## ProjectTracker (new, `project_registry.rs`)

The *Project issue tracker setting* of the spec. Stored as JSON in `project_registry.issue_tracker`
(migration `0015`, new); `ProjectEntry.tracker: Option<ProjectTracker>`, `None` = not set yet
(research R6).

| Field | Type | Rule |
|---|---|---|
| `kind` | `TrackerKind` (new enum: `GithubIssues`, `Jira`, `None`) | Exactly one (FR-001). A two-tracker state is not representable. |
| `github` | `GithubIssuesLink` | Kept when `kind` is not `GithubIssues` (FR-015). |
| `origin` | `TrackerOrigin` (new enum: `Default`, `Migrated`, `User`) | `Default` for a project created outside the migration (research R6), replaced whole by the first report; `Migrated` once a report decided it; `User` after any save through the API, which the migration never changes (FR-012). |
| `notice` | `Option<TrackerNotice>` (new enum: `GithubIssuesTurnedOff`) | Set when the FR-012 rule picks *Jira* over *GitHub issues*; cleared by `DismissTrackerNotice` or a user save (US2 scenario 8). |
| `notice_dismissed` | `bool` | Set with the clear; the migration never sets the notice again once true (one-time). |

The Jira connection is the existing `ProjectEntry.jira: Option<ProjectJira>` (`JiraLink { site,
project_key, email }`, `base_url`), kept when `kind` is not `Jira` (FR-015).

Validation (one pure function `ProjectTracker::check(&self, jira: Option<&ProjectJira>,
remote_host: Option<&str>) -> Result<(), TrackerProblem>`, new):

- `kind = Jira` needs `jira.connection` with non-blank site, key and email; `TrackerProblem::
  MissingJiraField(field)` names the first missing one (edge case: empty fields).
- `github.repository`, when set, is on the project remote's host (`TrackerProblem::OtherHost`).
- Blank text is "not entered" (trimmed before the check).

## GithubIssuesLink (new)

| Field | Type | Rule |
|---|---|---|
| `repository` | `Option<GithubRepo>` (`github.rs`) | Parsed by `GithubRepo::parse_entry` (new): `owner/name`, HTTPS or SSH URL, trailing `.git`; anything else refused with the reason, nothing saved. `None` = the project remote's repository (FR-003). |

The credential is the project's existing `ProjectEntry.token` mapping or the owner rule
(`choose_project_token`), applied to the repository read.

## Project Jira credential (new, orchestrator only)

`<data_dir>/jira-tokens/<project-id>`, 0600, value `SecretToken` (redacting `Debug`, no
`Serialize`). `JiraTokenStore` (new, `crates/micold-daemon/src/orchestrator/jira_tokens.rs`):
`saved(project) -> bool`, `set(project, SecretToken)`, `clear(project)`, `read(project) ->
Option<SecretToken>` (orchestrator reads only). Removed by `delete_project` with the project and
named in its credential list (FR-015). Never written to a reply or a log (FR-006).

## OrderTracker (new, `work_order.rs`)

What a daemon needs of the setting: `{ kind: TrackerKind, github_repository: Option<GithubRepo> }`.
`WorkOrder.tracker: Option<OrderTracker>`, sent only to a daemon that announced
`issue-tracker/1` and only when the project's `tracker` is set. The daemon holds it in memory with
the task; nothing is persisted.

## TrackerReport (new, orchestrator SQL, migration `0015`)

The *Migration state* on the orchestrator side. Table `tracker_reports`:

| Column | Type | Rule |
|---|---|---|
| `tenant`, `daemon_id`, `project_id` | key | One row per daemon and project it placed when it migrated. |
| `github_issues_on` | bool | The daemon's switch. |
| `jira_on` | bool | The daemon's switch. |

Rule `tracker_from_reports(reports, has_jira_connection, has_github_remote) -> (TrackerKind,
Option<TrackerNotice>)` (new, pure, `migration.rs`): *Jira* when any report has `jira_on` and the
project has a Jira connection; else *GitHub issues* when any has `github_issues_on` and the project
has a GitHub remote; else *None*; the notice when both held. Applied by origin (contracts/
migration.md, Import step 2): `NULL` or `Default` take the result whole; `Migrated` takes the kind
only when it rises (*None* < *GitHub issues* < *Jira*) and the notice whenever the result carries
it and it was not dismissed; `User` is never changed. Because the result is a function of the set
of reports and the kind only rises between report-derived settings, kind and notice are the same in
any order of reports (FR-012, US2 scenario 6).

The daemon side keeps `migration-3.pending` and `migration-3.confirmed` in `migration_files.rs`,
as steps 1 and 2 do. The orchestrator's `migrations` ledger (`db/daemon_migrations.rs`
`SqlMigrationStore`) records step 3 rows like steps 1 and 2.

## State transitions

```text
tracker NULL / Default ──first report (rule, whole)──▶ Migrated(kind) ──report raising kind or adding notice──▶ Migrated(kind', notice)
     │                               │
     └────────── user save ──────────┴──────────▶ User(kind)  (no report changes it)
```

Daemon side, per project: `own switches` ──order with `tracker`──▶ `task's tracker` (FR-013).
Jira token on a daemon: held ──ack names the project as holding a credential──▶ deleted on
`MigrationConfirmed`.

## Wire changes (client API, `crates/micold-core/src/client_api/messages.rs`)

- `RegistryProject` gains `tracker: Option<ProjectTracker>`, `jira_token_saved: bool`,
  `tracker_lagging: Vec<String>` (daemon ids placing it without `issue-tracker/1`).
- `ProjectPatch` gains `tracker: Option<ProjectTracker>` (written whole, origin forced to `User`).
- New `ClientMsg` variants: `SetProjectJiraToken { identity, token: Option<SecretText> }`,
  `DismissTrackerNotice { identity }`.
- Daemon protocol (`protocol/messages.rs`, `migration.rs`): `ClientMsg::MigrationStart { format:
  Some(3) }`; `MigrationUpload` gains `github_issues_on: Option<bool>`, `jira_on: Option<bool>`
  (format 3 only) and `UploadedProject.jira_token: Option<SecretToken>` (format 3 only);
  `MigrationAck.credential_held: Vec<String>` (new, `#[serde(default)]`); `WorkOrder.tracker`. `PROTOCOL_VERSION` bumps; `MIN_COMPATIBLE_PROTOCOL_VERSION`
  stays (all additions are optional fields gated on capabilities).
