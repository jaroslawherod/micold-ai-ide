//! #2126 M6 T050, T057 (US4, FR-012, FR-024, SC-005, SC-010; contracts/migration.md step 1): a
//! daemon that announces `migration/1` links to an orchestrator with the token store; its projects
//! and per-daemon token move into the registry, the token is mapped to its projects, and the token
//! file is deleted only after the confirmation while `projects.json` stays. A link cut at any step
//! is resumed by the next link under the same migration id and duplicates nothing; two daemons on
//! one repository give one entry with both placements; an older daemon migrates nothing.
//!
//! #2126 M8 T062 (US8, FR-023, SC-010; step 2, `migration/2`): after step 1 the daemon's projects'
//! Jira settings move into the registry unchanged, a retry duplicates nothing, and the daemon keeps
//! its files (M9 deletes them).
// unix-only: the fixtures run `git`.
#![cfg(unix)]

use micold_core::workspaces::depth::{Depth, Standing};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::fleet::migration::{MigrationUpload, UploadedProject, FORMAT_1, FORMAT_2};
use micold_core::sessions::session::ShellInstanceId;
use micold_core::trackers::github_tokens;
use micold_core::workspaces::project_registry::{JiraLink, ProjectJira};
use micold_daemon::fleet::migration_files;
use micold_daemon::platform::state::DaemonState;
use micold_orchestrator::platform::runtime::Clock;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::trackers::tokens::TokenService;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::support::within;
use crate::ws_support::{fast, Api, Ws};

const OLD_TOKEN: &str = "github_pat_OLD_DAEMON_TOKEN";
const APP: &str = "remote:github.com/acme/app";
const MIGRATION: &str = "0b9d6a52-1c6e-4f0e-9d7a-2f1b8c3d4e5f";

/// A checkout of `github.com/acme/app` and a GitHub directory holding [`OLD_TOKEN`].
struct Box {
    repo: tempfile::TempDir,
    github_root: tempfile::TempDir,
}

impl Box {
    fn new() -> Self {
        let repo = tempfile::tempdir().unwrap();
        init_repo(repo.path());
        git(
            repo.path(),
            &["remote", "add", "origin", "https://github.com/acme/app.git"],
        );
        let github_root = tempfile::tempdir().unwrap();
        github_tokens::save_token(&github_root.path().join("github"), Some(OLD_TOKEN)).unwrap();
        Self { repo, github_root }
    }

    fn github(&self) -> PathBuf {
        self.github_root.path().join("github")
    }

    fn pending(&self, id: &str) {
        std::fs::write(self.github().join(migration_files::MARKER), id).unwrap();
    }
}

async fn link(api: &Api, id: &str, b: &Box, older: bool) -> crate::linked_daemon::Daemon {
    let github = b.github();
    let setup = move |state: &DaemonState| state.set_github_tokens_dir(github);
    let catalog = catalog(b.repo.path(), vec![]);
    if older {
        api.older_daemon_with(id, catalog, setup).await
    } else {
        api.daemon_with(id, catalog, setup).await
    }
}

async fn tokens(ws: &mut Ws) -> Vec<Value> {
    let reply = ws.ask(json!({"id":80,"type":"list_github_tokens"})).await;
    reply["tokens"].as_array().cloned().unwrap_or_default()
}

async fn registry(ws: &mut Ws) -> Vec<Value> {
    let reply = ws
        .ask(json!({"id":81,"type":"list_project_registry"}))
        .await;
    reply["projects"].as_array().cloned().unwrap_or_default()
}

/// Waits until the daemon has applied the confirmation in `github`: token file and marker gone.
async fn token_file_gone(github: &Path) {
    // The confirmation's last step removes the marker, after the token file and the record: wait
    // for it, or an assertion on either races the daemon.
    within("the token file is deleted and the marker removed", async {
        while github_tokens::token_saved(github) || migration_files::pending(github).is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
}

fn assert_one_token_mapped(tokens: &[Value], name: &str) {
    let named: Vec<&Value> = tokens.iter().filter(|t| t["name"] == name).collect();
    assert_eq!(named.len(), 1, "one {name}: {tokens:?}");
    assert_eq!(named[0]["mapped_projects"], json!([APP]), "{tokens:?}");
    assert_eq!(named[0]["saved"], true, "{tokens:?}");
}

/// T057, SC-005: the upgraded pair migrates the project and the token; the token file goes only
/// after the confirmation and the daemon keeps its project.
#[tokio::test(flavor = "multi_thread")]
async fn an_upgraded_pair_migrates_projects_and_token_and_keeps_the_projects_file() {
    let b = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = link(&api, "d1", &b, false).await;
    token_file_gone(&b.github()).await;
    assert!(b.github().join(migration_files::CONFIRMED).exists());
    assert_eq!(migration_files::pending(&b.github()), None);
    let mut ws = api.client().await;
    assert_one_token_mapped(&tokens(&mut ws).await, "daemon-d1");
    let projects = registry(&mut ws).await;
    let app = projects
        .iter()
        .find(|p| p["identity"] == APP)
        .unwrap_or_else(|| panic!("no {APP}: {projects:?}"));
    assert_eq!(app["placements"][0]["daemon"], "d1", "{app}");
    assert_eq!(
        app["repository_url"], "https://github.com/acme/app",
        "{app}"
    );
    let (catalog, _) = daemon.state.welcome_payload();
    assert_eq!(catalog.projects.len(), 1, "the daemon keeps its project");
}

/// T050, SC-010: a link cut before the upload arrived, after the import and after the
/// confirmation was recorded each resume under the same id with no duplicate.
#[tokio::test(flavor = "multi_thread")]
async fn a_cut_at_each_step_resumes_with_no_duplicate() {
    for recorded in [None, Some(false), Some(true)] {
        let b = Box::new();
        b.pending(MIGRATION);
        let api = Api::start_with_tokens(fast(), move |dir, clock: Arc<dyn Clock>| {
            let Some(confirmed) = recorded else { return };
            let service =
                TokenService::open(StoreHandle::open_sqlite(dir).unwrap(), dir, clock).unwrap();
            let upload = MigrationUpload {
                format: FORMAT_1,
                migration_id: MIGRATION.to_owned(),
                projects: Vec::new(),
                token: Some(SecretToken::new(OLD_TOKEN)),
            };
            service.import_migration("d1", &upload).unwrap();
            if confirmed {
                service.confirm_migration("d1", MIGRATION).unwrap();
            }
        })
        .await;
        let _daemon = link(&api, "d1", &b, false).await;
        token_file_gone(&b.github()).await;
        let mut ws = api.client().await;
        let tokens = tokens(&mut ws).await;
        let named: Vec<&Value> = tokens.iter().filter(|t| t["name"] == "daemon-d1").collect();
        assert_eq!(named.len(), 1, "{recorded:?}: one token: {tokens:?}");
        assert_eq!(tokens.len(), 1, "{recorded:?}: nothing else: {tokens:?}");
    }
}

/// T050: a link cut mid-migration leaves the daemon's files; the next link finishes it, and the
/// daemon of a confirmed migration uploads nothing again.
#[tokio::test(flavor = "multi_thread")]
async fn a_relink_after_the_confirmation_changes_nothing() {
    let b = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = link(&api, "d1", &b, false).await;
    token_file_gone(&b.github()).await;
    daemon.drop_link();
    github_tokens::save_token(&b.github(), Some("github_pat_NEW_AFTER")).unwrap();
    let _again = link(&api, "d1", &b, false).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert!(
        github_tokens::token_saved(&b.github()),
        "a confirmed daemon is not migrated again"
    );
    let mut ws = api.client().await;
    assert_one_token_mapped(&tokens(&mut ws).await, "daemon-d1");
}

/// #2126 M7 (review A F3): a daemon that relinks inside one poll of `migrate_linked`, as an upgrade
/// restart does, is never seen offline, and still gets a second migration run on its new link.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_relinks_between_two_polls_is_migrated_again() {
    let first = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = link(&api, "d1", &first, false).await;
    token_file_gone(&first.github()).await;
    // Closed and linked again with no wait: its files hold a token and no confirmation.
    daemon.drop_link();
    let second = Box::new();
    let _again = link(&api, "d1", &second, false).await;
    token_file_gone(&second.github()).await;
}

/// FR-024: two daemons on one repository give one registry entry with both placements, and each
/// daemon's token under its own name.
#[tokio::test(flavor = "multi_thread")]
async fn two_daemons_on_one_repository_give_one_entry() {
    let (one, two) = (Box::new(), Box::new());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d1 = link(&api, "d1", &one, false).await;
    let _d2 = link(&api, "d2", &two, false).await;
    token_file_gone(&one.github()).await;
    token_file_gone(&two.github()).await;
    let mut ws = api.client().await;
    let projects = registry(&mut ws).await;
    let apps: Vec<&Value> = projects.iter().filter(|p| p["identity"] == APP).collect();
    assert_eq!(apps.len(), 1, "{projects:?}");
    let daemons: Vec<&str> = apps[0]["placements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["daemon"].as_str())
        .collect();
    assert_eq!(daemons, ["d1", "d2"], "{projects:?}");
    let tokens = tokens(&mut ws).await;
    // The first imported is mapped; the second keeps its name and maps nothing taken.
    assert!(
        tokens.iter().any(|t| t["name"] == "daemon-d1"),
        "{tokens:?}"
    );
    assert!(
        tokens.iter().any(|t| t["name"] == "daemon-d2"),
        "{tokens:?}"
    );
}

/// T050 (review B F3): a session running when its daemon is migrated goes on running: a terminal
/// session with its shell open is on the daemon before it links, the migration finishes, and the
/// session is still listed with its shell live.
#[tokio::test(flavor = "multi_thread")]
async fn a_running_session_survives_the_migration() {
    let b = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let github = b.github();
    let session = std::sync::Arc::new(std::sync::Mutex::new(None));
    let started = Arc::clone(&session);
    let daemon = api
        .daemon_with("d1", catalog(b.repo.path(), vec![]), move |state| {
            state.set_github_tokens_dir(github);
            let project = state.welcome_payload().0.projects[0].path.clone();
            let id = state
                .create_session_in_mode(
                    &project,
                    "",
                    micold_core::sessions::session::AiCli::default(),
                    micold_core::sessions::session::SessionKind::Terminal,
                    micold_core::sessions::session::PermissionMode::default(),
                    micold_core::sessions::occupancy::Additional::Yes,
                    Standing::worker(Depth(0)),
                )
                .unwrap();
            state.open_shell(id, ShellInstanceId(1)).unwrap();
            *started.lock().unwrap() = Some(id);
        })
        .await;
    let session = session.lock().unwrap().expect("a session started");
    token_file_gone(&b.github()).await;
    let (catalog, _) = daemon.state.welcome_payload();
    let running = catalog
        .projects
        .iter()
        .flat_map(|p| &p.sessions)
        .find(|s| s.id == session)
        .unwrap_or_else(|| panic!("session {session:?} is gone"));
    assert!(
        running.live_shells.contains(&ShellInstanceId(1)),
        "{running:?}"
    );
}

/// Review A F5: a daemon that announces `migration/1` and `work-order/1` but holds no task token
/// (no task sockets, as on Windows) is not migrated: the orchestrator could never hand its token
/// back, so its token file stays and no token is imported.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_task_tokens_keeps_its_token_file() {
    let b = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut held = catalog(b.repo.path(), vec![]);
    held.set_daemon_id("d1".parse().unwrap());
    let state = Arc::new(DaemonState::new(held));
    state.set_github_tokens_dir(b.github());
    let daemon =
        crate::linked_daemon::Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_TASK_TOKEN);
        });
    daemon.listed_online(&api.orchestrator).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert!(github_tokens::token_saved(&b.github()));
    let mut ws = api.client().await;
    assert!(tokens(&mut ws).await.is_empty());
}

/// FR-025, US4-2: an older daemon is not migrated: its token file stays.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_keeps_its_token_file() {
    let b = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = link(&api, "d1", &b, true).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert!(github_tokens::token_saved(&b.github()));
    let mut ws = api.client().await;
    assert!(tokens(&mut ws).await.is_empty());
}

/// The Jira settings the daemon keeps for `acme/app` in the step 2 tests.
fn app_jira() -> ProjectJira {
    ProjectJira {
        connection: Some(JiraLink {
            site: "https://acme.atlassian.net".to_owned(),
            project_key: "APP".to_owned(),
            email: "dev@acme.test".to_owned(),
        }),
        base_url: Some("https://jira.acme.test".to_owned()),
    }
}

/// Daemon `id` on `b`, with [`app_jira`] in its settings for its project.
async fn link_with_jira(api: &Api, id: &str, b: &Box) -> crate::linked_daemon::Daemon {
    let github = b.github();
    let setup = move |state: &DaemonState| {
        state.set_github_tokens_dir(github);
        let path = state.welcome_payload().0.projects[0].path.clone();
        let (connection, base_url) = app_jira().check().unwrap();
        let key = micold_core::trackers::jira::connection_key(&path);
        state
            .set_jira_connection(&micold_core::platform::settings::JiraConnectionChange {
                project: key.clone(),
                change: micold_core::platform::settings::JiraChange::Upsert(connection.unwrap()),
            })
            .unwrap();
        state
            .set_jira_base_url(&micold_core::platform::settings::JiraBaseUrlChange {
                project: key,
                url: base_url,
            })
            .unwrap();
    };
    api.daemon_with(id, catalog(b.repo.path(), vec![]), setup)
        .await
}

/// Waits until the daemon recorded step 2 confirmed and removed its marker.
async fn step_two_confirmed(github: &Path) {
    within("step 2 is recorded confirmed", async {
        while !github.join(migration_files::CONFIRMED_2).exists()
            || migration_files::pending_2(github).is_some()
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
}

fn app_of(projects: &[Value]) -> Value {
    let apps: Vec<&Value> = projects.iter().filter(|p| p["identity"] == APP).collect();
    assert_eq!(apps.len(), 1, "one {APP}: {projects:?}");
    apps[0].clone()
}

/// T062, SC-010: step 2 brings the project's Jira settings into the registry unchanged; the daemon
/// keeps its settings and `projects.json` (only step 1's token file goes).
#[tokio::test(flavor = "multi_thread")]
async fn step_two_brings_the_jira_settings_and_the_daemon_keeps_its_files() {
    let b = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = link_with_jira(&api, "d1", &b).await;
    token_file_gone(&b.github()).await;
    step_two_confirmed(&b.github()).await;
    let mut ws = api.client().await;
    let app = app_of(&registry(&mut ws).await);
    assert_eq!(app["jira"], json!(app_jira()), "{app}");
    let (catalog, settings) = daemon.state.welcome_payload();
    assert_eq!(catalog.projects.len(), 1, "the daemon keeps its project");
    let key = micold_core::trackers::jira::connection_key(&catalog.projects[0].path);
    assert!(
        settings.jira_connections.contains_key(&key) && settings.jira_base_urls.contains_key(&key),
        "the daemon keeps its Jira settings"
    );
}

/// T062, SC-010: step 2 cut before the upload arrived, after the import and after the
/// confirmation was recorded resumes under the same id: one entry, settings unchanged.
#[tokio::test(flavor = "multi_thread")]
async fn a_cut_in_step_two_resumes_with_no_duplicate() {
    for recorded in [None, Some(false), Some(true)] {
        let b = Box::new();
        std::fs::write(b.github().join(migration_files::MARKER_2), MIGRATION).unwrap();
        let path = b.repo.path().to_string_lossy().into_owned();
        let api = Api::start_with_tokens(fast(), move |dir, clock: Arc<dyn Clock>| {
            let Some(confirmed) = recorded else { return };
            let service =
                TokenService::open(StoreHandle::open_sqlite(dir).unwrap(), dir, clock).unwrap();
            let project = UploadedProject {
                path,
                name: "app".to_owned(),
                remote_url: None,
                identity: APP.to_owned(),
                default_branch: None,
                jira: None,
            };
            // Step 1 placed the project before the cut (step 2 adds no entry, review A F2).
            let step_one = MigrationUpload {
                format: micold_core::fleet::migration::FORMAT_1,
                migration_id: "step-1".to_owned(),
                projects: vec![project.clone()],
                token: None,
            };
            service.import_migration("d1", &step_one).unwrap();
            let upload = MigrationUpload {
                format: FORMAT_2,
                migration_id: MIGRATION.to_owned(),
                projects: vec![UploadedProject {
                    jira: Some(app_jira()),
                    ..project
                }],
                token: None,
            };
            service.import_migration("d1", &upload).unwrap();
            if confirmed {
                service.confirm_migration("d1", MIGRATION).unwrap();
            }
        })
        .await;
        let _daemon = link_with_jira(&api, "d1", &b).await;
        step_two_confirmed(&b.github()).await;
        assert_eq!(
            std::fs::read_to_string(b.github().join(migration_files::CONFIRMED_2)).unwrap(),
            MIGRATION,
            "{recorded:?}: the same id"
        );
        let mut ws = api.client().await;
        let projects = registry(&mut ws).await;
        let app = app_of(&projects);
        assert_eq!(app["jira"], json!(app_jira()), "{recorded:?}: {app}");
        assert_eq!(app["placements"].as_array().map(Vec::len), Some(1), "{app}");
    }
}

/// US8 (FR-026): a project whose Jira settings the user already edited keeps every part it holds
/// through step 2; a part it lacks is filled from the daemon's (review A F3).
#[tokio::test(flavor = "multi_thread")]
async fn step_two_never_replaces_settings_the_registry_holds() {
    let b = Box::new();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let edited = json!({"base_url":"https://edited.example.org"});
    let saved = ws
        .ask(json!({"id":1,"type":"update_project","project":APP,"patch":{"jira":edited}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    let _daemon = link_with_jira(&api, "d1", &b).await;
    step_two_confirmed(&b.github()).await;
    let app = app_of(&registry(&mut ws).await);
    let kept_and_filled = ProjectJira {
        base_url: Some("https://edited.example.org".to_owned()),
        ..app_jira()
    };
    assert_eq!(app["jira"], json!(kept_and_filled), "{app}");
}
