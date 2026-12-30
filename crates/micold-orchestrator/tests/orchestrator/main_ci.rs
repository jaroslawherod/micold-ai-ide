//! #2905: the watching of CI on the default branch, over the store and a scripted GitHub.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::coordinator::{CoordinatorChoices, CoordinatorRecord};
use micold_core::coordination::main_ci::{JobResult, RepoState, Run, Workflow};
use micold_core::coordination::message::{
    MessageKind, MessageStore, NewMessage, StatePatch, RUNTIME_SENDER,
};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::{MemoryUnitStore, StoreError};
use micold_core::platform::local_time::rfc3339_utc;
use micold_core::platform::process::RunOutcome;
use micold_core::trackers::github::{GhRunner, GithubRepo};
use micold_e2e::trackers::fake_github_runs::Runs;
use micold_orchestrator::coordination::main_ci_store::SqlMainCiStore;
use micold_orchestrator::coordination::main_ci_watch::{
    cycle_once, watched, Budget, CiEnv, Memory,
};
use micold_orchestrator::coordination::messages::Pointer;
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::pr_watch::{repository_url_of, Source};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::workspaces::projects_store::ProjectRow;
use serde_json::{json, Value};

use crate::store_support::dialect_handles;
use crate::ws_settings::LogBuffer;

const REPO: &str = "octo/repo";

fn store(db: &Arc<StoreHandle>) -> SqlMainCiStore {
    SqlMainCiStore::new(Arc::clone(db), TenantId::default())
}

fn messages(db: &Arc<StoreHandle>, coordinator: &str) -> Vec<String> {
    let store = SqlMessageStore::new(Arc::clone(db), TenantId::default());
    let all = store.list(coordinator).unwrap();
    all.into_iter().map(|(m, _)| m.message.request_id).collect()
}

fn sample(branch: &str) -> RepoState {
    let run = Run {
        id: 1,
        attempt: 2,
        workflow: 7,
        number: 4,
        commit: "abc".to_owned(),
        url: "https://github.com/octo/repo/actions/runs/1".to_owned(),
        created_at: "2026-12-28T09:00:00Z".to_owned(),
    };
    let jobs = [("lint".to_owned(), JobResult { run, failed: true })];
    let ci = Workflow {
        name: "CI".to_owned(),
        jobs: jobs.into(),
    };
    let told = [(7, ["lint".to_owned(), String::new()].into())];
    RepoState {
        branch: branch.to_owned(),
        since: "2026-12-27T09:00:00Z".to_owned(),
        read_to: None,
        listed_at: Some(1_000),
        ci: [(7, true)].into(),
        live: Default::default(),
        seen: Default::default(),
        unread: vec![],
        workflows: [(7, ci)].into(),
        told: [("c1".to_owned(), told.into())].into(),
    }
}

fn budget(cycle: i64) -> Budget {
    Budget {
        cycle,
        branch: 2,
        look: 3,
        other: vec![4, 5],
    }
}

fn message(request: &str) -> NewMessage {
    NewMessage {
        coordinator: "c1".to_owned(),
        kind: MessageKind::Event,
        from_session: RUNTIME_SENDER.to_owned(),
        to_session: None,
        unit: None,
        request_id: request.to_owned(),
        reply_to: None,
        subject: "main_ci_failed".to_owned(),
        body: "{}".to_owned(),
        options: vec![],
        outcome: None,
        prs: vec![],
        event_type: Some("main_ci_failed".to_owned()),
    }
}

#[test]
fn state_and_requests_are_kept_apart_and_read_by_a_reopened_store() {
    for (dialect, db, _keep) in dialect_handles() {
        let first = store(&db);
        assert_eq!(first.load(REPO).unwrap(), (None, Budget::default()));
        first.save_requests(REPO, &budget(1), None).unwrap();
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (None, budget(1)), "no state before a list, {dialect}");
        let stored = first.save(REPO, &sample("main"), &[], 9).unwrap();
        assert_eq!(stored, Some(vec![]), "{dialect}");
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (Some(sample("main")), budget(1)), "{dialect}");
        first.save_requests(REPO, &budget(6), None).unwrap();
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (Some(sample("main")), budget(6)), "{dialect}");
        let learned = Some(&sample("trunk"));
        first.save_requests(REPO, &budget(7), learned).unwrap();
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (Some(sample("trunk")), budget(7)), "{dialect}");
        let other = store(&db).load("octo/other").unwrap();
        assert_eq!(other, (None, Budget::default()), "{dialect}");
    }
    let dir = tempfile::tempdir().unwrap();
    let open = || StoreHandle::open_sqlite(dir.path()).unwrap();
    store(&open()).save(REPO, &sample("main"), &[], 9).unwrap();
    let read = store(&open()).load(REPO).unwrap();
    assert_eq!(read, (Some(sample("main")), Budget::default()));
}

#[test]
fn a_state_and_its_events_are_kept_together_or_not_at_all() {
    for (dialect, db, _keep) in dialect_handles() {
        let store = store(&db);
        let events = [message("a"), message("b")];
        let stored = store.save(REPO, &sample("main"), &events, 9).unwrap();
        let ids: Vec<String> = stored
            .unwrap()
            .into_iter()
            .map(|m| m.message.request_id)
            .collect();
        assert_eq!(ids, ["a", "b"], "{dialect}");
        assert_eq!(messages(&db, "c1").len(), 2, "{dialect}");
        // "b" is there, so "c" and the state stay out with it.
        let events = [message("c"), message("b")];
        let stored = store.save(REPO, &sample("trunk"), &events, 9).unwrap();
        assert_eq!(stored, None, "{dialect}");
        assert_eq!(messages(&db, "c1").len(), 2, "{dialect}");
        let (state, _) = store.load(REPO).unwrap();
        assert_eq!(state, Some(sample("main")), "{dialect}");
    }
}

#[test]
fn a_state_that_cannot_be_read_is_an_error_and_stays() {
    for (dialect, db, _keep) in dialect_handles() {
        let sql = "INSERT INTO main_ci (tenant_id, repository, state, requests) \
                   VALUES ('default', 'octo/repo', '{\"branch\":1}', '{}')";
        let put = async { sqlx::query(sql).execute(db.pool()).await.map(|_| ()) };
        db.block_on(put).unwrap().unwrap();
        for _ in 0..2 {
            let read = store(&db).load(REPO);
            assert!(
                matches!(read, Err(StoreError::Corrupt { .. })),
                "{dialect}: {read:?}"
            );
        }
    }
}

/// 2026-12-28T10:00:00Z.
const NOW: i64 = 1_798_452_000;
const PROJECT: &str = "remote:github.com/octo/repo";
/// Another project with the same repository.
const FORK: &str = "remote:github.com/acme/suite";
const GOOD: &[(&str, &str)] = &[("lint", "success"), ("e2e", "success")];
const LINT: &[(&str, &str)] = &[("lint", "failure"), ("e2e", "success")];
/// A job hit its time limit, so GitHub says that the run was cancelled, and the job that sums up failed.
const SLOW: &[(&str, &str)] = &[("slow", "cancelled"), ("all", "failure")];

/// One request GitHub got.
#[derive(Debug, Clone)]
struct Asked {
    at: i64,
    token: String,
    path: String,
    /// What the store said of the requests then.
    budget: Budget,
}

/// GitHub: the scripted runs of [`REPO`], and what it was asked.
struct GitHub {
    db: Arc<StoreHandle>,
    now: Mutex<i64>,
    /// The default branch.
    branch: Mutex<String>,
    runs: Mutex<BTreeMap<u64, Value>>,
    /// Token to the head of every answer to it, instead of the right one.
    refused: Mutex<BTreeMap<String, String>>,
    asked: Mutex<Vec<Asked>>,
}

struct Gh(Arc<GitHub>, String);

impl std::fmt::Debug for Gh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Gh")
    }
}

impl GhRunner for Gh {
    fn run(&self, args: Vec<String>, _timeout: std::time::Duration) -> RunOutcome {
        assert_eq!(args[..4], ["api", "--hostname", "github.com", "--include"]);
        let path = args[4].clone();
        let at = *self.0.now.lock().unwrap();
        let (_, budget) = store(&self.0.db).load(REPO).unwrap();
        self.0.asked.lock().unwrap().push(Asked {
            at,
            token: self.1.clone(),
            path: path.clone(),
            budget,
        });
        let answer = |head: &str, body: Value| RunOutcome::Exited {
            code: 0,
            stdout: format!("HTTP/1.1 {head}\r\n\r\n{body}").into_bytes(),
            stderr: String::new(),
        };
        if let Some(head) = self.0.refused.lock().unwrap().get(&self.1) {
            if head == "timeout" {
                return RunOutcome::TimedOut {
                    stderr: String::new(),
                };
            }
            return answer(head, json!({"message": "no"}));
        }
        if path == format!("repos/{REPO}") {
            return answer(
                "200 OK",
                json!({"default_branch": *self.0.branch.lock().unwrap()}),
            );
        }
        let mut runs = Runs::new();
        let all: Vec<Value> = self.0.runs.lock().unwrap().values().cloned().collect();
        assert!(runs.script(&json!({"repo": REPO, "runs": all})));
        let (status, body) = runs.answer(&format!("/{path}")).expect("a known request");
        answer(&format!("{status} X"), body)
    }
}

/// The orchestrator as far as a cycle needs it.
struct World {
    db: Arc<StoreHandle>,
    github: Arc<GitHub>,
    messages: SqlMessageStore,
    units: MemoryUnitStore,
    memory: Memory,
    /// The coordinators that run, all there are, and their projects.
    running: BTreeSet<String>,
    records: BTreeMap<String, Vec<String>>,
    rows: Vec<ProjectRow>,
    tokens: BTreeMap<String, String>,
    now: i64,
    _dir: Option<tempfile::TempDir>,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::over(StoreHandle::open_sqlite(dir.path()).unwrap());
    world._dir = Some(dir);
    world
}

impl World {
    /// `c1` runs and has [`PROJECT`], which has the token `good`.
    fn over(db: Arc<StoreHandle>) -> Self {
        let github = GitHub {
            db: Arc::clone(&db),
            now: Mutex::new(NOW),
            branch: Mutex::new("main".to_owned()),
            runs: Mutex::default(),
            refused: Mutex::default(),
            asked: Mutex::default(),
        };
        let mut world = Self {
            messages: SqlMessageStore::new(Arc::clone(&db), TenantId::default()),
            db,
            github: Arc::new(github),
            units: MemoryUnitStore::default(),
            memory: Memory::default(),
            running: BTreeSet::new(),
            records: BTreeMap::new(),
            rows: Vec::new(),
            tokens: BTreeMap::new(),
            now: NOW,
            _dir: None,
        };
        world.project(PROJECT, "https://github.com/octo/repo", Some("good"));
        world.coordinator("c1", &[PROJECT]);
        world
    }

    fn project(&mut self, identity: &str, url: &str, token: Option<&str>) {
        self.rows.push(ProjectRow {
            identity: identity.to_owned(),
            repository_url: Some(url.to_owned()),
            ..ProjectRow::default()
        });
        let token = token.map(|token| (identity.to_owned(), token.to_owned()));
        self.tokens.extend(token);
    }

    fn coordinator(&mut self, id: &str, projects: &[&str]) {
        self.running.insert(id.to_owned());
        let projects = projects.iter().map(|p| (*p).to_owned()).collect();
        self.records.insert(id.to_owned(), projects);
    }

    /// The run `id` of the default branch, which ended `ago` seconds before now.
    fn ended(&self, id: u64, ago: i64, conclusion: &str, jobs: &[(&str, &str)]) {
        let jobs: Vec<Value> = jobs
            .iter()
            .map(|(name, how)| json!({"name": name, "conclusion": how}))
            .collect();
        let branch = self.github.branch.lock().unwrap().clone();
        let run = json!({"id": id, "attempt": 1, "workflow_id": 7, "name": "CI", "number": id,
            "event": "push", "branch": branch, "status": "completed", "conclusion": conclusion,
            "sha": format!("sha{id}"), "created_at": rfc3339_utc(self.now - ago), "jobs": jobs});
        self.github.runs.lock().unwrap().insert(id, run);
    }

    /// The run `id` was started again, and its attempt `attempt` ended.
    fn again(&self, id: u64, attempt: u64, conclusion: &str, jobs: &[(&str, &str)]) {
        self.ended(id, 60, conclusion, jobs);
        self.github.runs.lock().unwrap().get_mut(&id).unwrap()["attempt"] = json!(attempt);
    }

    /// Writes `patch` over the state of the only event of `c1`.
    fn patch_event(&self, patch: StatePatch) {
        let all = self.messages.list("c1").unwrap();
        assert_eq!(all.len(), 1);
        self.messages.patch(&all[0].0.id, &patch).unwrap();
    }

    /// Notes the line of the only event as typed, as `coordinator_wakes::type_line` does: a
    /// coordinator's event is not marked when its pointer is made (#3230).
    fn typed(&self) {
        self.patch_event(StatePatch {
            pointer_pending: Some(true),
            ..StatePatch::default()
        });
    }

    fn refuse(&self, token: &str, head: &str) {
        let mut refused = self.github.refused.lock().unwrap();
        refused.insert(token.to_owned(), head.to_owned());
    }

    fn answer_again(&self, token: &str) {
        self.github.refused.lock().unwrap().remove(token);
    }

    /// Every repository that is due is read, now.
    fn round(&mut self) -> Vec<Pointer> {
        *self.github.now.lock().unwrap() = self.now;
        let record = |(id, projects): (&String, &Vec<String>)| CoordinatorRecord {
            id: CoordinatorId::new(id.clone()),
            name: id.clone(),
            creator: None,
            created_at: 1,
            projects: projects.clone(),
            choices: CoordinatorChoices::default(),
            auto_fix: true,
        };
        let records: Vec<CoordinatorRecord> = self.records.iter().map(record).collect();
        let source_of = |project: &str, label: &str| Source {
            repo: repository_url_of(project, label, &self.rows)
                .as_deref()
                .and_then(GithubRepo::from_remote_url),
            token: self.tokens.get(project).cloned().map(SecretToken::new),
        };
        let all = watched(&self.running, &records, &self.rows, &source_of);
        let store = store(&self.db);
        let coordinators = self.records.keys().cloned().collect();
        let env = CiEnv {
            store: &store,
            messages: &self.messages,
            units: &self.units,
            coordinators: &coordinators,
            now: self.now,
            clock: &|| self.now,
            every: 40,
        };
        let github = &self.github;
        let runner_of = |token: SecretToken| -> Box<dyn GhRunner> {
            Box::new(Gh(Arc::clone(github), token.expose().to_owned()))
        };
        let mut pointers = Vec::new();
        for of in &all {
            pointers.extend(cycle_once(&env, of, &mut self.memory, &runner_of).0);
        }
        pointers
    }

    /// A round, 40 seconds after the last one.
    fn next_round(&mut self) -> Vec<Pointer> {
        self.now += 40;
        self.round()
    }

    /// The bodies of the events of `coordinator`.
    fn events(&self, coordinator: &str) -> Vec<Value> {
        let all = self.messages.list(coordinator).unwrap();
        let body = |(m, _): (micold_core::coordination::message::StoredMessage, _)| {
            assert_eq!(m.message.kind, MessageKind::Event);
            assert_eq!(m.message.to_session, None, "for the coordinator itself");
            assert_eq!(m.message.from_session, RUNTIME_SENDER);
            let body: Value = serde_json::from_str(&m.message.body).unwrap();
            assert_eq!(m.message.event_type.as_deref(), body["type"].as_str());
            body
        };
        all.into_iter().map(body).collect()
    }

    /// The requests since the last call.
    fn asked(&self) -> Vec<Asked> {
        std::mem::take(&mut *self.github.asked.lock().unwrap())
    }
}

/// Runs `f` and gives what it logs.
fn logged(f: impl FnOnce()) -> String {
    let log = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    tracing::subscriber::with_default(subscriber, f);
    let bytes = log.0.lock().unwrap().clone();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn one_cycle_tells_the_coordinator_of_a_failed_run_and_wakes_it() {
    let mut w = world();
    w.ended(1, 900, "success", GOOD);
    assert_eq!(w.round(), []);
    assert_eq!(w.events("c1"), [] as [Value; 0]);
    w.ended(2, 60, "failure", LINT);
    let pointers = w.next_round();
    assert_eq!(pointers.len(), 1);
    assert_eq!(pointers[0].coordinator, "c1");
    assert_eq!(pointers[0].session, None);
    let events = w.events("c1");
    assert_eq!(events.len(), 1, "{events:?}");
    let event = &events[0];
    assert_eq!(event["type"], "main_ci_failed");
    assert_eq!(event["project"], PROJECT);
    assert_eq!(event["repository"], "repo");
    assert_eq!(event["branch"], "main");
    assert_eq!(event["commit"], "sha2");
    assert_eq!(event["run"]["number"], 2);
    let jobs = json!([{"name": "lint", "new": true}]);
    assert_eq!(event["failed_jobs"], jobs);
}

#[test]
fn each_coordinator_with_the_project_is_told_and_no_other() {
    let mut w = world();
    w.project("remote:github.com/octo/other", "/srv/other", Some("good"));
    w.coordinator("c2", &[PROJECT]);
    w.coordinator("c3", &["remote:github.com/octo/other"]);
    w.ended(1, 60, "failure", LINT);
    let mut told: Vec<String> = w.round().into_iter().map(|p| p.coordinator).collect();
    told.sort();
    assert_eq!(told, ["c1", "c2"]);
    for (id, count) in [("c1", 1), ("c2", 1), ("c3", 0)] {
        assert_eq!(w.events(id).len(), count, "{id}");
    }
}

#[test]
fn a_stopped_coordinator_is_told_when_it_runs_again() {
    let mut w = world();
    w.coordinator("c2", &[PROJECT]);
    w.running.remove("c2");
    w.ended(1, 60, "failure", LINT);
    w.round();
    assert_eq!((w.events("c1").len(), w.events("c2").len()), (1, 0));
    w.running.insert("c2".to_owned());
    w.next_round();
    assert_eq!(w.events("c2").len(), 1);
}

#[test]
fn a_project_that_is_not_selected_any_more_gives_nothing() {
    let mut w = world();
    w.coordinator("c2", &[PROJECT]);
    w.round();
    w.coordinator("c1", &[]);
    w.ended(1, 0, "failure", LINT);
    w.next_round();
    assert_eq!((w.events("c1").len(), w.events("c2").len()), (0, 1));
    // Nobody has it: it is not read.
    w.coordinator("c2", &[]);
    w.asked();
    w.next_round();
    assert_eq!(w.asked().len(), 0);
}

#[test]
fn two_projects_with_one_repository_give_one_event_and_one_read() {
    let mut w = world();
    w.project(FORK, "git@github.com:Octo/Repo.git", Some("good"));
    w.coordinator("c1", &[FORK, PROJECT]);
    w.coordinator("c2", &[PROJECT]);
    w.ended(1, 60, "failure", LINT);
    w.round();
    let events = w.events("c1");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["project"], FORK, "the first one that has it");
    assert_eq!(w.events("c2")[0]["project"], PROJECT);
    let asked = w.asked();
    let lists = asked
        .iter()
        .filter(|a| a.path.contains("/runs?branch=main"));
    assert_eq!(lists.count(), 2, "the newest runs and those in progress");
}

#[test]
fn a_coordinator_hears_only_what_a_token_of_its_projects_may_read() {
    // Whichever of the two tokens comes first.
    for refused in [PROJECT, FORK] {
        let mut w = world();
        w.project(FORK, "https://github.com/octo/repo", Some("good"));
        w.tokens.insert(refused.to_owned(), "bad".to_owned());
        w.coordinator("c2", &[FORK]);
        w.refuse("bad", "401 Unauthorized");
        w.ended(1, 60, "failure", LINT);
        w.round();
        let counts = (w.events("c1").len(), w.events("c2").len());
        let want = if refused == PROJECT { (0, 1) } else { (1, 0) };
        assert_eq!(counts, want, "refused for {refused}");
    }
}

#[test]
fn a_second_token_that_lists_the_runs_is_only_proved() {
    let mut w = world();
    w.project(FORK, "https://github.com/octo/repo", Some("second"));
    w.coordinator("c2", &[FORK]);
    w.ended(1, 60, "failure", LINT);
    w.round();
    assert_eq!((w.events("c1").len(), w.events("c2").len()), (1, 1));
    let asked = w.asked();
    // The project of the second token is the first by its name.
    let of = |token: &str| asked.iter().filter(|a| a.token == token).count();
    assert_eq!(of("good"), 1, "{asked:?}");
    assert!(of("second") > 3, "{asked:?}");
}

#[test]
fn a_repository_that_is_not_on_github_or_has_no_token_is_not_read() {
    let mut w = world();
    w.tokens.clear();
    w.project(
        "remote:gitlab.com/a/b",
        "https://gitlab.com/a/b",
        Some("good"),
    );
    w.coordinator("c1", &[PROJECT, "remote:gitlab.com/a/b"]);
    let text = logged(|| {
        w.round();
        w.next_round();
    });
    assert_eq!(w.asked().len(), 0);
    assert_eq!(w.events("c1").len(), 0);
    assert_eq!(text.matches("no_token").count(), 1, "{text}");
    assert!(!text.contains("gitlab"), "{text}");
}

#[test]
fn a_repository_that_cannot_be_read_gives_no_event_and_one_line_in_the_log() {
    for (head, reason) in [
        ("401 Unauthorized", "token_refused"),
        ("403 Forbidden", "no_access"),
        ("404 Not Found", "no_access"),
        ("429 Too Many Requests", "rate_limited"),
        ("502 Bad Gateway", "unavailable"),
        ("200 OK", "unavailable"),
        ("timeout", "unavailable"),
    ] {
        let mut w = world();
        w.tokens.insert(PROJECT.to_owned(), "s3cret".to_owned());
        w.ended(1, 900, "success", GOOD);
        w.round();
        let known = |w: &World| store(&w.db).load(REPO).unwrap().0.unwrap();
        let before = known(&w);
        w.refuse("s3cret", head);
        w.ended(2, 0, "failure", LINT);
        let text = logged(|| {
            for _ in 0..9 {
                w.next_round();
            }
        });
        assert_eq!(text.matches(reason).count(), 1, "{head}: {text}");
        assert!(text.contains(REPO), "{head}: {text}");
        assert!(!text.contains("s3cret"), "{head}: {text}");
        assert_eq!(w.events("c1").len(), 0, "{head}");
        assert_eq!(known(&w), before, "{head}");
        w.answer_again("s3cret");
        w.next_round();
        assert_eq!(w.events("c1").len(), 1, "{head}");
        // The next time it fails is logged again.
        w.refuse("s3cret", head);
        let text = logged(|| drop(w.next_round()));
        assert_eq!(text.matches(reason).count(), 1, "{head}: {text}");
    }
}

#[test]
fn a_state_that_cannot_be_read_stops_the_watching_of_its_repository() {
    let mut w = world();
    let sql = "INSERT INTO main_ci (tenant_id, repository, state, requests) \
               VALUES ('default', 'octo/repo', '{\"branch\":1}', '{}')";
    let put = async { sqlx::query(sql).execute(w.db.pool()).await.map(|_| ()) };
    w.db.block_on(put).unwrap().unwrap();
    let text = logged(|| {
        w.round();
        w.next_round();
    });
    assert_eq!(text.matches("cannot be read").count(), 1, "{text}");
    assert_eq!(w.asked().len(), 0);
}

#[test]
fn a_restart_tells_nothing_again_and_still_tells_the_recovery() {
    for (dialect, db, _keep) in dialect_handles() {
        let mut w = World::over(Arc::clone(&db));
        w.ended(1, 900, "failure", LINT);
        assert_eq!(w.round().len(), 1, "{dialect}");
        w.typed();
        let runs = w.github.runs.lock().unwrap().clone();
        let mut w = World::over(db);
        *w.github.runs.lock().unwrap() = runs;
        w.now = NOW;
        for _ in 0..3 {
            assert_eq!(w.next_round(), [], "{dialect}");
        }
        assert_eq!(w.events("c1").len(), 1, "{dialect}");
        w.ended(2, 0, "success", GOOD);
        w.next_round();
        let events = w.events("c1");
        assert_eq!(events.len(), 2, "{dialect}");
        assert_eq!(events[1]["type"], "main_ci_recovered", "{dialect}");
        assert_eq!(events[1]["run"]["number"], 2, "{dialect}");
    }
}

#[test]
fn a_run_that_breaks_more_when_started_again_has_two_events() {
    let mut w = world();
    w.ended(1, 60, "failure", LINT);
    w.round();
    w.again(1, 2, "failure", LINT);
    w.next_round();
    assert_eq!(w.events("c1").len(), 1, "the same failure");
    let both = [("lint", "failure"), ("e2e", "failure")];
    w.again(1, 3, "failure", &both);
    w.next_round();
    let events = w.events("c1");
    assert_eq!(events.len(), 2, "{events:?}");
    let jobs = json!([{"name": "e2e", "new": true}, {"name": "lint", "new": false}]);
    assert_eq!(events[1]["failed_jobs"], jobs);
    assert_eq!(events[0]["run"], events[1]["run"]);
}

#[test]
fn a_new_default_branch_begins_anew() {
    let mut w = world();
    w.ended(1, 60, "failure", &[("lint", "success"), ("e2e", "failure")]);
    w.round();
    assert_eq!(w.events("c1").len(), 1);
    *w.github.branch.lock().unwrap() = "trunk".to_owned();
    w.now += 300;
    w.ended(2, 60, "failure", &[("lint", "failure")]);
    w.round();
    let events = w.events("c1");
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1]["type"], "main_ci_failed");
    assert_eq!(events[1]["branch"], "trunk");
    let jobs = json!([{"name": "lint", "new": true}]);
    assert_eq!(events[1]["failed_jobs"], jobs);
    // The job that was broken on the old branch is not waited for.
    w.ended(3, 0, "success", &[("lint", "success")]);
    w.next_round();
    let events = w.events("c1");
    assert_eq!(events.len(), 3, "{events:?}");
    assert_eq!(events[2]["type"], "main_ci_recovered");
    assert_eq!(events[2]["branch"], "trunk");
}

#[test]
fn a_clock_that_was_set_back_does_not_stop_the_reading() {
    let mut w = world();
    w.ended(1, 60, "failure", LINT);
    w.round();
    assert_eq!(w.events("c1").len(), 1);
    w.asked();
    w.now -= 1800;
    let both = [("lint", "failure"), ("e2e", "failure")];
    w.again(1, 2, "failure", &both);
    w.round();
    let paths: Vec<String> = w.asked().into_iter().map(|a| a.path).collect();
    let branch = format!("repos/{REPO}");
    assert!(paths.contains(&branch), "read before its time: {paths:?}");
    assert_eq!(w.events("c1").len(), 2);
}

#[test]
fn an_event_without_its_pointer_gets_it_after_a_restart() {
    let mut w = world();
    w.ended(1, 60, "failure", LINT);
    assert_eq!(w.round().len(), 1);
    assert_eq!(w.next_round(), []);
    // As if the process had stopped after the event was stored.
    w.patch_event(StatePatch {
        pointer_pending: Some(false),
        ..StatePatch::default()
    });
    w.memory = Memory::default();
    let pointers = w.next_round();
    assert_eq!(pointers.len(), 1);
    assert_eq!(pointers[0].coordinator, "c1");
    assert_eq!(w.events("c1").len(), 1, "no second message");
    w.typed();
    w.memory = Memory::default();
    assert_eq!(w.next_round(), [], "it has one");
    // One that was read needs none.
    w.patch_event(StatePatch {
        acked_at: Some(w.now),
        ..StatePatch::default()
    });
    w.memory = Memory::default();
    assert_eq!(w.next_round(), []);
}

#[test]
fn a_store_that_takes_no_note_does_not_hold_the_pointer_back() {
    let mut w = world();
    let sql = "CREATE TRIGGER broken BEFORE UPDATE ON message_state \
        BEGIN SELECT RAISE(ABORT, 'no'); END";
    let run = async { sqlx::query(sql).execute(w.db.pool()).await.map(|_| ()) };
    w.db.block_on(run).unwrap().unwrap();
    w.ended(1, 60, "failure", LINT);
    // A coordinator's event is noted only after its line was typed (#3230).
    assert_eq!(w.round().len(), 1);
    assert_eq!(w.next_round(), []);
    assert_eq!(w.events("c1").len(), 1);
}

#[test]
fn the_same_failure_after_an_outage_is_not_told_again() {
    let mut w = world();
    w.ended(1, 60, "failure", LINT);
    w.round();
    w.refuse("good", "timeout");
    w.next_round();
    w.next_round();
    w.ended(2, 0, "failure", LINT);
    w.now += 7_200;
    w.next_round();
    w.answer_again("good");
    assert_eq!(w.next_round(), []);
    assert_eq!(w.events("c1").len(), 1);
    // The failure ends while GitHub gives no answer.
    w.refuse("good", "503 X");
    w.next_round();
    w.ended(3, 0, "success", GOOD);
    w.next_round();
    assert_eq!(w.events("c1").len(), 1);
    w.answer_again("good");
    w.next_round();
    assert_eq!(w.events("c1").len(), 2);
    assert_eq!(w.events("c1")[1]["type"], "main_ci_recovered");
}

/// Whether `asked` is counted against the 55 requests beside the regular ones. One run is asked for
/// only by the look at an old run here, as nothing leaves a gap.
fn is_other(asked: &Asked) -> bool {
    let of_run = asked.path.rsplit_once("/runs/").map(|(_, id)| id);
    if of_run.is_some_and(|id| id.parse::<u64>().is_ok()) {
        return false;
    }
    let regular = [
        "/actions/runs?branch=main&per_page=30&page=1&",
        "/actions/runs?branch=main&per_page=100&page=1&",
        "&status=in_progress&per_page=100&page=1&",
    ];
    asked.path != format!("repos/{REPO}") && !regular.iter().any(|part| asked.path.contains(part))
}

#[test]
fn at_most_300_requests_are_sent_in_any_hour_also_over_a_restart() {
    let mut w = world();
    let mut asked: Vec<Asked> = Vec::new();
    let mut id = 0;
    for round in 0..200 {
        for _ in 0..3 {
            id += 1;
            let (how, jobs) = match id % 8 {
                0 | 4 => ("failure", LINT),
                1 | 5 => ("cancelled", &[][..]),
                2 => ("cancelled", SLOW),
                _ => ("success", GOOD),
            };
            w.ended(id, 1, how, jobs);
        }
        w.next_round();
        asked.extend(w.asked());
        if round == 30 || round == 95 {
            assert_eq!(asked.last().unwrap().budget.other.len(), 55);
            w.memory = Memory::default();
        }
    }
    for first in &asked {
        let of_hour = |a: &&Asked| a.at >= first.at && a.at < first.at + 3_600;
        let count = asked.iter().filter(of_hour).count();
        assert!(count <= 300, "{count} from {}", first.at);
        let others = asked.iter().filter(of_hour).filter(|a| is_other(a));
        assert!(others.count() <= 55, "from {}", first.at);
    }
}

#[test]
fn a_time_is_saved_before_its_request_is_sent() {
    let mut w = world();
    w.ended(1, 7_200, "failure", LINT);
    w.round();
    // It is on the list no more, so it is looked at.
    for id in 2..40 {
        w.ended(id, 100 - id as i64, "success", &[("e2e", "success")]);
    }
    for _ in 0..4 {
        w.next_round();
    }
    let asked = w.asked();
    let looks = asked.iter().filter(|a| a.path.ends_with("/runs/1"));
    let mut looks: Vec<i64> = looks.map(|a| a.at).collect();
    assert!(looks.len() >= 2, "{asked:?}");
    looks.windows(2).for_each(|w| assert!(w[1] - w[0] >= 80));
    looks.dedup();
    let mut others = 0;
    for a in &asked {
        assert_eq!(a.budget.cycle, a.at, "{a:?}");
        if a.path == format!("repos/{REPO}") {
            assert_eq!(a.budget.branch, a.at, "{a:?}");
        } else if a.path.ends_with("/runs/1") {
            assert_eq!(a.budget.look, a.at, "{a:?}");
        } else if is_other(a) {
            others += 1;
            assert_eq!(a.budget.other.len(), others, "{a:?}");
            assert_eq!(a.budget.other.last(), Some(&a.at), "{a:?}");
        }
    }
    assert!(others > 1);
}

#[test]
fn the_distances_hold_over_a_restart() {
    let mut w = world();
    w.round();
    let start = w.now;
    let read = |w: &mut World, after: i64| -> Vec<String> {
        w.now = start + after;
        w.memory = Memory::default();
        w.round();
        w.asked().into_iter().map(|a| a.path).collect()
    };
    // The branch, the two lists, and the newest run of each kind, as there is none.
    assert_eq!(read(&mut w, 0).len(), 6, "the first round's requests");
    assert_eq!(read(&mut w, 39).len(), 0);
    assert_eq!(read(&mut w, 40).len(), 2);
    assert_eq!(read(&mut w, 79).len(), 0);
    assert_eq!(
        read(&mut w, 299).len(),
        2,
        "the branch was read at the start"
    );
    let paths = read(&mut w, 340);
    assert_eq!(paths.len(), 3, "{paths:?}");
    assert_eq!(paths[0], format!("repos/{REPO}"));
}

#[test]
fn jobs_of_passed_runs_leave_requests_for_what_an_event_needs() {
    let mut w = world();
    for id in 1..=60 {
        w.ended(id, 600 - id as i64, "success", GOOD);
    }
    w.round();
    let others = |w: &World| w.asked().iter().filter(|a| is_other(a)).count();
    assert_eq!(others(&w), 35);
    w.next_round();
    assert_eq!(others(&w), 0);
    w.ended(61, 0, "failure", LINT);
    w.next_round();
    assert_eq!(others(&w), 1);
    assert_eq!(w.events("c1").len(), 1);
    // A passed run that is newer than a broken job is read at once too.
    w.ended(62, 0, "success", GOOD);
    w.next_round();
    assert_eq!(others(&w), 1);
}

#[test]
fn a_cancelled_run_with_a_failed_job_is_told_in_one_cycle() {
    for (dialect, db, _keep) in dialect_handles() {
        let mut w = World::over(db);
        w.ended(1, 900, "success", GOOD);
        w.round();
        w.ended(2, 0, "cancelled", SLOW);
        assert_eq!(w.next_round().len(), 1, "{dialect}");
        let events = w.events("c1");
        assert_eq!(events.len(), 1, "{dialect}: {events:?}");
        assert_eq!(events[0]["type"], "main_ci_failed", "{dialect}");
        assert_eq!(events[0]["run"]["number"], 2, "{dialect}");
        let jobs = json!([{"name": "all", "new": true}, {"name": "slow", "new": true}]);
        assert_eq!(events[0]["failed_jobs"], jobs, "{dialect}");
    }
}

#[test]
fn a_replaced_run_costs_one_request_once_and_hides_no_failure() {
    let mut w = world();
    // A day in which newer pushes replaced 30 runs, and one run failed in between.
    for id in 1..=31 {
        let (how, jobs) = match id {
            15 => ("failure", LINT),
            _ => ("cancelled", &[][..]),
        };
        w.ended(id, 80_000 - 2_000 * id as i64, how, jobs);
    }
    let jobs_read = |w: &World| -> Vec<String> {
        let asked = w.asked().into_iter().filter(is_other);
        asked.map(|a| a.path).collect()
    };
    assert_eq!(w.round().len(), 1);
    let mut paths = jobs_read(&w);
    assert_eq!(paths.len(), 31, "{paths:?}");
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 31, "each of them once");
    let events = w.events("c1");
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["run"]["number"], 15);
    w.next_round();
    w.memory = Memory::default();
    w.next_round();
    assert_eq!(jobs_read(&w), [] as [String; 0], "none is read again");
    assert_eq!(w.events("c1").len(), 1);
}
