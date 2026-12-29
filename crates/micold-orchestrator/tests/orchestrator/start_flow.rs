//! The start flow's store (#2778 M2, T026): migration 0022 in both dialects, placement
//! reservations (120 s bound, released on failure, cleared by a restart) and the token each
//! repository of a project is reached with (FR-082). The workspace and `CoordinatorCall` cases
//! follow with `start_flow.rs` and `coordinator_calls.rs` (T029, T031).

use std::sync::Arc;

use micold_core::fleet::record::TenantId;
use micold_core::platform::protocol::messages::SecretText;
use micold_orchestrator::coordination::reservations_store::{
    Reserve, SqlReservationStore, RESERVATION_SECS,
};
use micold_orchestrator::platform::runtime::Services;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::trackers::tokens::ChosenToken;

fn exec(handle: &StoreHandle, sql: &'static str) -> Result<(), sqlx::Error> {
    handle
        .block_on(async { sqlx::query(sql).execute(handle.pool()).await.map(|_| ()) })
        .unwrap()
}

fn handles() -> Vec<(&'static str, Arc<StoreHandle>, Box<dyn std::any::Any>)> {
    let dir = tempfile::tempdir().unwrap();
    let mut out: Vec<(&'static str, Arc<StoreHandle>, Box<dyn std::any::Any>)> = vec![(
        "sqlite",
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        Box::new(dir),
    )];
    if let Some(db) = super::store_support::PostgresDatabase::create() {
        let handle = StoreHandle::open_postgres(&db.url, None, 4).unwrap();
        out.push(("postgres", handle, Box::new(db)));
    }
    out
}

#[test]
fn migration_0022_adds_unit_session_and_workspace_reservations_and_warnings_in_both_dialects() {
    for (dialect, handle, _keep) in handles() {
        exec(
            &handle,
            "SELECT session_id, workspace FROM units WHERE 1 = 0",
        )
        .unwrap_or_else(|e| panic!("{dialect}: units columns: {e}"));
        exec(
            &handle,
            "INSERT INTO placement_reservations \
             (tenant_id, id, daemon_id, unit_ref, created_at, expires_at) \
             VALUES ('t', 'r1', 'd1', 'c/p/w', 1, 121)",
        )
        .unwrap_or_else(|e| panic!("{dialect}: reservation: {e}"));
        assert!(
            exec(
                &handle,
                "INSERT INTO placement_reservations \
                 (tenant_id, id, daemon_id, unit_ref, created_at, expires_at) \
                 VALUES ('t', 'r2', 'd2', 'c/p/w', 1, 121)",
            )
            .is_err(),
            "{dialect}: one open reservation per key"
        );
        exec(
            &handle,
            "INSERT INTO project_settings_warnings (tenant_id, project, key, kind, args, last_seen) \
             VALUES ('t', 'p', 'ignored:web:hooks', 'ignored_item', '{}', 1)",
        )
        .unwrap_or_else(|e| panic!("{dialect}: warning: {e}"));
    }
}

fn reservations(handle: &Arc<StoreHandle>) -> SqlReservationStore {
    SqlReservationStore::new(Arc::clone(handle), TenantId::default())
}

/// FR-012, SC-006: one open reservation per unit key; a failed start releases it so the next
/// candidate is tried; an unconfirmed one counts for nothing after 120 s, and the key can be
/// reserved again.
#[test]
fn a_reservation_holds_headroom_until_released_or_120_s_pass() {
    for (dialect, handle, _keep) in handles() {
        let store = reservations(&handle);
        let now = 1_000;
        let Reserve::Held(first) = store.reserve("d1", "c/a/feat", now).unwrap() else {
            panic!("{dialect}: first reserve")
        };
        assert_eq!(store.held("d1", now).unwrap(), 1, "{dialect}");
        assert!(
            matches!(
                store.reserve("d2", "c/a/feat", now + 1).unwrap(),
                Reserve::InFlight
            ),
            "{dialect}: one open reservation per key"
        );
        store.release(&first).unwrap();
        assert_eq!(store.held("d1", now).unwrap(), 0, "{dialect}: released");
        let Reserve::Held(_) = store.reserve("d2", "c/a/feat", now + 2).unwrap() else {
            panic!("{dialect}: retried on the next candidate")
        };
        let later = now + 2 + RESERVATION_SECS;
        assert_eq!(store.held("d2", later).unwrap(), 0, "{dialect}: expired");
        assert!(
            matches!(
                store.reserve("d1", "c/a/feat", later).unwrap(),
                Reserve::Held(_)
            ),
            "{dialect}: an expired reservation gives way"
        );
    }
}

/// data-model.md: an orchestrator start deletes every reservation row.
#[test]
fn an_orchestrator_start_releases_the_reservations_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    reservations(&handle).reserve("d1", "c/a/x", 10).unwrap();
    let clock: Arc<dyn micold_orchestrator::platform::runtime::Clock> =
        super::support::TestClock::new(1);
    Services::open(Arc::clone(&handle), dir.path(), clock).unwrap();
    assert_eq!(reservations(&handle).held("d1", 10).unwrap(), 0);
}

#[test]
fn a_restart_deletes_every_reservation() {
    for (dialect, handle, _keep) in handles() {
        let store = reservations(&handle);
        store.reserve("d1", "c/a/x", 10).unwrap();
        store.reserve("d2", "c/b/y", 10).unwrap();
        assert_eq!(store.clear_all().unwrap(), 2, "{dialect}");
        assert_eq!(
            store.held("d1", 10).unwrap() + store.held("d2", 10).unwrap(),
            0
        );
    }
}

fn chosen(choice: ChosenToken) -> String {
    match choice {
        ChosenToken::Token { name, .. } => format!("token {name}"),
        ChosenToken::Unsaved { name } => format!("unsaved {name}"),
        ChosenToken::Ambiguous(mut names) => {
            names.sort();
            format!("ambiguous {}", names.join(","))
        }
        ChosenToken::None => "none".to_owned(),
    }
}

/// FR-082 (plan, *Placement and tokens per repository*): the project's mapping wins for every
/// repository; else the owner rule per repository; two tokens of one owner resolve none; a
/// repository without a URL resolves none.
#[test]
fn each_repository_resolves_its_token_by_mapping_then_owner() {
    let dir = tempfile::tempdir().unwrap();
    let clock: Arc<dyn micold_orchestrator::platform::runtime::Clock> =
        super::support::TestClock::new(1);
    let services = Services::open(
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        dir.path(),
        clock,
    )
    .unwrap();
    let pat = |v: &str| SecretText::new(format!("github_pat_{v}"));
    services
        .tokens
        .add("t", "acme", &pat("A"), Some("acme"))
        .unwrap();
    services
        .tokens
        .add("t", "web1", &pat("W1"), Some("webco"))
        .unwrap();
    let rows = services
        .tokens
        .add("t", "web2", &pat("W2"), Some("webco"))
        .unwrap();
    let mapped = rows.iter().find(|r| r.name == "web1").unwrap().id.clone();
    let project = "remote:github.com/acme/api";
    let resolve = |url: Option<&str>| {
        chosen(
            services
                .tokens
                .resolve_for_repository(project, url)
                .unwrap(),
        )
    };
    assert_eq!(
        resolve(Some("https://github.com/acme/api.git")),
        "token acme"
    );
    assert_eq!(
        resolve(Some("https://github.com/webco/web.git")),
        "ambiguous web1,web2"
    );
    assert_eq!(resolve(Some("https://github.com/other/x.git")), "none");
    assert_eq!(resolve(None), "none", "a NULL-URL repository");
    services.projects.map("t", project, Some(&mapped)).unwrap();
    assert_eq!(
        resolve(Some("https://github.com/acme/api.git")),
        "token web1"
    );
    assert_eq!(
        resolve(Some("https://github.com/webco/web.git")),
        "token web1"
    );
    assert_eq!(
        resolve(None),
        "none",
        "a mapping does not reach a repository without a URL"
    );
}

/// FR-095: a workspace's warnings are recorded at creation, one row per distinct warning, and
/// listed newest first.
#[test]
fn workspace_warnings_are_recorded_once_each_and_listed_newest_first() {
    use micold_core::workspaces::multi_repository::Warning;
    use micold_orchestrator::workspaces::workspace_warnings::WorkspaceWarnings;
    for (dialect, handle, _keep) in handles() {
        let store = WorkspaceWarnings::new(Arc::clone(&handle), TenantId::default());
        let clash = Warning::SkillClash {
            skill: "lint".into(),
            harness: "api".into(),
            other: "web".into(),
        };
        let hooks = Warning::Ignored {
            repository: "web".into(),
            item: "hooks".into(),
        };
        store.record("p", &[clash.clone(), hooks], 10).unwrap();
        store.record("p", &[clash], 20).unwrap();
        let list = store.list("p").unwrap();
        assert_eq!(list.len(), 2, "{dialect}: {list:?}");
        assert_eq!(list[0].kind, "skill_clash", "{dialect}");
        assert_eq!(list[0].args["skill"], "lint");
        assert_eq!(list[0].last_seen, 20);
        assert_eq!(list[1].kind, "ignored_item");
        assert!(store.list("other").unwrap().is_empty());
    }
}

mod service {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    use micold_core::coordination::placement::{Candidate, PlacedRepository};
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_orchestrator::coordination::start_flow::{start_unit, StartOps, StartRefusal};
    use micold_orchestrator::fleet::directory::ApiError;

    use super::*;

    /// Daemons that fail the repositories or starts named, and record every call.
    #[derive(Default)]
    struct Fake {
        fail_worktree: Vec<(&'static str, &'static str)>,
        fail_start: Vec<&'static str>,
        /// The daemons that do not take a flow, and the code that each refuses it with.
        no_flow: Vec<(&'static str, &'static str)>,
        /// Breaks the reservation store once the session has started.
        drop_reservations_on_start: Option<Arc<StoreHandle>>,
        calls: Mutex<Vec<String>>,
    }

    impl StartOps for Fake {
        fn hand_flow(&self, daemon: &str) -> Result<(), ApiError> {
            let refused = self.no_flow.iter().find(|(d, _)| *d == daemon);
            refused.map_or(Ok(()), |(_, code)| {
                Err(match *code {
                    "timeout" => ApiError::new(ErrorCode::Timeout, "no answer"),
                    "refused" => ApiError::refused(*code, "it cannot read the flow"),
                    _ => ApiError::refused(*code, "it needs micold 9.9.9 or later"),
                })
            })
        }
        fn prepare_session(&self, _: &micold_core::coordination::coordinator::WorkerSession) {}
        fn create_worktree(
            &self,
            daemon: &str,
            repository: &PlacedRepository,
            branch: &str,
        ) -> Result<String, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("make {daemon} {}", repository.label));
            if self
                .fail_worktree
                .iter()
                .any(|(d, r)| *d == daemon && *r == repository.label)
            {
                return Err("clone failed".into());
            }
            Ok(format!("/{daemon}/{}/{branch}", repository.label))
        }
        fn remove_worktree(&self, daemon: &str, path: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("remove {daemon} {path}"));
        }
        fn start_session(&self, daemon: &str, worktrees: &[String]) -> Result<String, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("start {daemon} {}", worktrees.len()));
            if self.fail_start.contains(&daemon) {
                return Err("start failed".into());
            }
            if let Some(handle) = &self.drop_reservations_on_start {
                exec(handle, "DROP TABLE placement_reservations").unwrap();
            }
            Ok(format!("s-{daemon}"))
        }
        fn stop_session(&self, daemon: &str, session: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("stop {daemon} {session}"));
        }
    }

    fn repos(labels: &[&str]) -> Vec<PlacedRepository> {
        labels
            .iter()
            .map(|l| PlacedRepository {
                id: (*l).into(),
                label: (*l).into(),
                url: Some(format!("https://github.com/o/{l}")),
            })
            .collect()
    }

    fn daemon(id: &str, load: u64, clonable: &[&str]) -> Candidate {
        Candidate {
            daemon: id.into(),
            healthy: true,
            current_version: true,
            headroom: true,
            load,
            placements: BTreeSet::new(),
            clonable: clonable.iter().map(|s| (*s).to_string()).collect(),
            git_author: Some(false),
        }
    }

    fn store() -> (SqlReservationStore, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        (reservations(&handle), dir)
    }

    /// SC-013: three repositories, one workspace of three worktrees in label order, one session.
    #[test]
    fn a_three_repository_project_starts_one_session_over_three_worktrees() {
        let (res, _dir) = store();
        let fake = Fake::default();
        let all = ["web", "api", "docs"];
        let started = start_unit(
            &res,
            &fake,
            &[daemon("d1", 0, &all)],
            &repos(&all),
            "c/a/x",
            "x",
            1,
        )
        .unwrap();
        assert_eq!(started.worktrees, ["/d1/api/x", "/d1/docs/x", "/d1/web/x"]);
        assert_eq!(started.session, "s-d1");
        assert_eq!(res.held("d1", 1).unwrap(), 0, "confirmed: released");
    }

    /// FR-012, FR-016: the first failing worktree deletes the ones made, releases the
    /// reservation and the next candidate starts it.
    #[test]
    fn a_failing_worktree_leaves_nothing_and_the_next_daemon_starts_it() {
        let (res, _dir) = store();
        let fake = Fake {
            fail_worktree: vec![("d1", "web")],
            ..Fake::default()
        };
        let all = ["api", "web"];
        let started = start_unit(
            &res,
            &fake,
            &[daemon("d1", 0, &all), daemon("d2", 1, &all)],
            &repos(&all),
            "c/a/x",
            "x",
            1,
        )
        .unwrap();
        assert_eq!(started.daemon, "d2");
        let calls = fake.calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            [
                "make d1 api",
                "make d1 web",
                "remove d1 /d1/api/x",
                "make d2 api",
                "make d2 web",
                "start d2 2",
            ]
        );
        assert_eq!(res.held("d1", 1).unwrap() + res.held("d2", 1).unwrap(), 0);
    }

    /// SC-006: a failing session start retries on the next daemon.
    /// A store error on release, after the session started, is not a failed start.
    #[test]
    fn a_release_error_after_a_start_leaves_the_start_a_success() {
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let res = reservations(&handle);
        let fake = Fake {
            drop_reservations_on_start: Some(Arc::clone(&handle)),
            ..Fake::default()
        };
        let started = start_unit(
            &res,
            &fake,
            &[daemon("d1", 0, &["api"])],
            &repos(&["api"]),
            "p / feat",
            "feat",
            10,
        )
        .expect("the session and its worktrees exist");
        assert_eq!(started.session, "s-d1");
        assert!(!fake
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("remove")));
    }

    #[test]
    fn a_failing_start_retries_on_the_next_daemon() {
        let (res, _dir) = store();
        let fake = Fake {
            fail_start: vec!["d1"],
            ..Fake::default()
        };
        let started = start_unit(
            &res,
            &fake,
            &[daemon("d1", 0, &["api"]), daemon("d2", 0, &["api"])],
            &repos(&["api"]),
            "c/a/x",
            "x",
            1,
        )
        .unwrap();
        assert_eq!(started.daemon, "d2");
        assert!(fake
            .calls
            .lock()
            .unwrap()
            .contains(&"remove d1 /d1/api/x".to_owned()));
    }

    /// #3060: a daemon that does not take the flow makes nothing, and the next one is tried. When none
    /// runs flows, the refusal says the release that is needed, and when one does and refuses it, what
    /// it said; when one could not take it now, a later start may.
    #[test]
    fn nothing_starts_on_a_daemon_that_does_not_take_the_flow() {
        let started = |no_flow: &[(&'static str, &'static str)]| {
            let (res, _dir) = store();
            let fake = Fake {
                no_flow: no_flow.to_vec(),
                ..Fake::default()
            };
            let both = [daemon("d1", 0, &["api"]), daemon("d2", 1, &["api"])];
            let started = start_unit(&res, &fake, &both, &repos(&["api"]), "k", "x", 1);
            assert_eq!(res.held("d1", 1).unwrap() + res.held("d2", 1).unwrap(), 0);
            (started, fake.calls.into_inner().unwrap())
        };
        let (on_the_next, calls) = started(&[("d1", "daemon_too_old")]);
        assert_eq!(on_the_next.unwrap().daemon, "d2");
        assert_eq!(calls, ["make d2 api", "start d2 1"]);
        let (none, calls) = started(&[("d1", "daemon_too_old"), ("d2", "daemon_too_old")]);
        let none = none.unwrap_err();
        assert_eq!(none.code(), "daemon_too_old");
        assert_eq!(none.cause(), "it needs micold 9.9.9 or later");
        assert!(calls.is_empty(), "{calls:?}");
        // What a daemon that runs flows says does not pass by itself, so it is no missing room.
        for refused in [
            [("d1", "daemon_too_old"), ("d2", "refused")],
            [("d1", "refused"), ("d2", "daemon_too_old")],
        ] {
            let (none, calls) = started(&refused);
            let none = none.unwrap_err();
            assert_eq!(none.code(), "flow_refused");
            assert_eq!(none.cause(), "it cannot read the flow");
            assert!(calls.is_empty(), "{calls:?}");
        }
        for lost in [
            [("d1", "daemon_too_old"), ("d2", "timeout")],
            [("d1", "timeout"), ("d2", "daemon_too_old")],
            [("d1", "timeout"), ("d2", "refused")],
        ] {
            let (none, calls) = started(&lost);
            assert_eq!(none.unwrap_err().code(), "no_capacity");
            assert!(calls.is_empty(), "{calls:?}");
        }
    }

    /// FR-012: no candidate is `no_capacity`; an unreachable repository is named, never a daemon.
    #[test]
    fn no_candidate_is_no_capacity_naming_the_repository() {
        let (res, _dir) = store();
        let fake = Fake::default();
        let none = start_unit(&res, &fake, &[], &repos(&["api"]), "k", "x", 1).unwrap_err();
        assert_eq!(none.code(), "no_capacity");
        let unreachable = start_unit(
            &res,
            &fake,
            &[daemon("d1", 0, &["api"])],
            &repos(&["api", "web"]),
            "k",
            "x",
            1,
        )
        .unwrap_err();
        assert_eq!(
            unreachable,
            StartRefusal::NoCapacity {
                repository: Some("web".into())
            }
        );
        assert!(unreachable.cause().contains("web") && !unreachable.cause().contains("d1"));
        let failing = Fake {
            fail_worktree: vec![("d1", "web")],
            ..Fake::default()
        };
        let all_failed = start_unit(
            &res,
            &failing,
            &[daemon("d1", 0, &["api", "web"])],
            &repos(&["api", "web"]),
            "k",
            "x",
            1,
        )
        .unwrap_err();
        assert!(all_failed.cause().contains("web"), "{}", all_failed.cause());
        assert!(fake.calls.lock().unwrap().is_empty(), "nothing made");
    }

    /// One start per unit at a time.
    #[test]
    fn a_second_start_of_the_same_unit_is_refused_while_one_is_in_flight() {
        let (res, _dir) = store();
        res.reserve("d1", "k", 1).unwrap();
        let refusal = start_unit(
            &res,
            &Fake::default(),
            &[daemon("d1", 0, &["api"])],
            &repos(&["api"]),
            "k",
            "x",
            2,
        )
        .unwrap_err();
        assert_eq!(refusal, StartRefusal::InFlight);
    }
}

/// FR-010, FR-014: a `CoordinatorCall` made as a worker or naming another coordinator's unit is
/// refused; a project outside the selection is `project_not_assigned`.
mod calls {
    use micold_core::coordination::coordinator::NewCoordinator;
    use micold_core::coordination::unit::NewUnit;
    use micold_core::fleet::store::{CoordinatorStore, UnitStore};
    use micold_orchestrator::coordination::coordinator_calls::{
        authorize_create, resolve_unit, CallRefusal, CallerRole, ProjectKey,
    };
    use micold_orchestrator::coordination::coordinators_store::SqlCoordinatorStore;
    use micold_orchestrator::coordination::daemons;
    use micold_orchestrator::coordination::units_store::SqlUnitStore;

    use super::*;

    #[test]
    fn only_the_owning_coordinator_reaches_its_units_and_selected_projects() {
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let coords = SqlCoordinatorStore::new(Arc::clone(&handle), TenantId::default());
        let units = SqlUnitStore::new(Arc::clone(&handle), TenantId::default());
        let mine = coords
            .create(NewCoordinator::new("mine", vec!["a".into()]).unwrap(), "t")
            .unwrap();
        let theirs = coords
            .create(
                NewCoordinator::new("theirs", vec!["a".into()]).unwrap(),
                "t",
            )
            .unwrap();
        units
            .start_unit(
                NewUnit::new("a", "feat", "d1")
                    .unwrap()
                    .for_coordinator(mine.id.clone()),
            )
            .unwrap();
        let me = CallerRole::Coordinator(mine.id.clone());
        let other = CallerRole::Coordinator(theirs.id.clone());

        let key = |name: &str| ProjectKey {
            identity: name.into(),
            name: name.into(),
        };
        assert_eq!(
            authorize_create(&coords, &me, &key("a")).unwrap().id,
            mine.id
        );
        assert_eq!(
            authorize_create(&coords, &me, &key("c")).unwrap_err(),
            CallRefusal::ProjectNotAssigned("c".into())
        );
        let worker = authorize_create(&coords, &CallerRole::Worker, &key("a")).unwrap_err();
        assert_eq!(worker.code(), "worker_create_worktree");

        let unit = resolve_unit(&units, &me, "read_session_output", "a / feat", &|_| None).unwrap();
        assert_eq!(unit.record.worktree, "feat");
        assert_eq!(
            resolve_unit(&units, &other, "read_session_output", "a / feat", &|_| None).unwrap_err(),
            CallRefusal::NotFound,
            "another coordinator's unit is unreachable"
        );
        assert_eq!(
            resolve_unit(
                &units,
                &CallerRole::Worker,
                "create_session",
                "a / feat",
                &|_| None
            )
            .unwrap_err()
            .code(),
            "worker_create_session"
        );
        assert_eq!(
            resolve_unit(&units, &me, "get_session", "d1:feat", &|_| None).unwrap_err(),
            CallRefusal::NotFound,
            "a daemon-qualified ref names no unit"
        );
    }

    struct Ops(std::sync::Mutex<Vec<String>>);
    impl micold_orchestrator::coordination::start_flow::StartOps for Ops {
        fn prepare_session(&self, _: &micold_core::coordination::coordinator::WorkerSession) {}
        fn create_worktree(
            &self,
            daemon: &str,
            repository: &micold_core::coordination::placement::PlacedRepository,
            branch: &str,
        ) -> Result<String, String> {
            self.0
                .lock()
                .unwrap()
                .push(format!("wt {daemon} {} {branch}", repository.label));
            Ok(format!("{daemon}#{branch}"))
        }
        fn remove_worktree(&self, daemon: &str, path: &str) {
            self.0.lock().unwrap().push(format!("rm {daemon} {path}"));
        }
        fn start_session(&self, daemon: &str, worktrees: &[String]) -> Result<String, String> {
            self.0
                .lock()
                .unwrap()
                .push(format!("session {daemon} {}", worktrees.len()));
            Ok("s1".into())
        }
        fn stop_session(&self, daemon: &str, session: &str) {
            self.0
                .lock()
                .unwrap()
                .push(format!("stop {daemon} {session}"));
        }
        fn prepare_workspace(&self, unit: &str, labels: &[String], harness: Option<&str>) {
            self.0
                .lock()
                .unwrap()
                .push(format!("workspace {unit} {} {harness:?}", labels.join(",")));
        }
        fn take_workspace_plan(
            &self,
        ) -> Option<micold_core::workspaces::multi_repository::WorkspacePlan> {
            Some(micold_core::workspaces::multi_repository::WorkspacePlan {
                warnings: vec![
                    micold_core::workspaces::multi_repository::Warning::Ignored {
                        repository: "web".into(),
                        item: "hooks".into(),
                    },
                ],
                ..Default::default()
            })
        }
    }

    /// FR-012, FR-014: `create_worktree` by a coordinator places the unit, records it as the
    /// coordinator's and names no daemon; a worker, an unselected project and a missing argument
    /// are refused with their codes and start nothing.
    #[test]
    fn create_worktree_places_records_and_refuses_without_naming_a_daemon() {
        use micold_core::coordination::placement::{Candidate, PlacedRepository};
        use micold_orchestrator::coordination::operations::create_worktree::{
            run as create_worktree, CallEnv,
        };
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let coords = SqlCoordinatorStore::new(Arc::clone(&handle), TenantId::default());
        let units = SqlUnitStore::new(Arc::clone(&handle), TenantId::default());
        let rs = reservations(&handle);
        let me = coords
            .create(
                NewCoordinator::new("me", vec!["a".into(), "m".into()]).unwrap(),
                "t",
            )
            .unwrap();
        let candidate = Candidate {
            daemon: "d1".into(),
            healthy: true,
            current_version: true,
            headroom: true,
            load: 0,
            placements: ["r1".to_owned(), "r2".to_owned()].into(),
            clonable: Default::default(),
            git_author: Some(false),
        };
        let ops = Ops(Default::default());
        let repos = |project: &str| {
            let one = |id: &str, label: &str| PlacedRepository {
                id: id.into(),
                label: label.into(),
                url: None,
            };
            if project == "m" {
                vec![one("r2", "web"), one("r1", "api")]
            } else {
                vec![one("r1", "api")]
            }
        };
        let warnings = micold_orchestrator::workspaces::workspace_warnings::WorkspaceWarnings::new(
            Arc::clone(&handle),
            TenantId::default(),
        );
        let env = CallEnv {
            worker_model: Default::default(),
            coordinators: &coords,
            units: &units,
            reservations: &rs,
            ops: &ops,
            candidates: &[candidate],
            project: &|_| None,
            repositories: &repos,
            harness: &|_| Some("api".to_owned()),
            access: &crate::coordinator_calls::with_all,
            warnings: Some(&warnings),
            now: 10,
        };
        let caller = CallerRole::Coordinator(me.id.clone());
        let ok = create_worktree(&env, &caller, r#"{"project":"a","branch":"feat"}"#).unwrap();
        assert_eq!(ok, r#"{"ref":"a / feat"}"#);
        let unit = units.live_unit("a", "feat").unwrap().unwrap();
        assert_eq!(unit.record.coordinator, me.id);
        assert!(!ok.contains("d1"), "no daemon in the result");
        assert!(unit.workspace.is_none(), "one repository: no workspace");
        // FR-097: a several-repository start keeps the harness and the sources read at start.
        create_worktree(&env, &caller, r#"{"project":"m","branch":"feat"}"#).unwrap();
        let workspace = units
            .live_unit("m", "feat")
            .unwrap()
            .unwrap()
            .workspace
            .unwrap();
        assert_eq!(workspace.repositories, ["api", "web"]);
        // The plan the start laid out is recorded for the project's settings (FR-095), and only a
        // several-repository start records one.
        let listed = warnings.list("m").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].kind, "ignored_item");
        assert!(warnings.list("a").unwrap().is_empty());
        assert!(ops
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|l| l == "workspace m / feat api,web Some(\"api\")"));
        assert_eq!(workspace.harness.as_deref(), Some("api"));
        assert_eq!(
            workspace.sources,
            [
                ("api".to_owned(), "d1#feat".to_owned()),
                ("web".to_owned(), "d1#feat".to_owned())
            ]
        );

        let refused =
            |caller: &CallerRole, args: &str| create_worktree(&env, caller, args).unwrap_err().code;
        assert_eq!(
            refused(&caller, r#"{"project":"c","branch":"x"}"#),
            "project_not_assigned"
        );
        assert_eq!(
            refused(&CallerRole::Worker, r#"{"project":"a","branch":"x"}"#),
            "worker_create_worktree"
        );
        assert_eq!(refused(&caller, r#"{"project":"a"}"#), "invalid_argument");
        assert_eq!(
            refused(&caller, r#"{"project":"a","branch":"feat"}"#),
            "internal"
        );
        assert_eq!(
            ops.0
                .lock()
                .unwrap()
                .iter()
                .filter(|l| l.starts_with("session"))
                .count(),
            3,
            "the multi-repository start and the duplicate each started a session"
        );
        assert!(ops.0.lock().unwrap().iter().any(|l| l.starts_with("rm d1")));
        assert!(
            ops.0.lock().unwrap().iter().any(|l| l == "stop d1 s1"),
            "the session started for a unit that could not be recorded is stopped"
        );
    }

    fn one_repo_env_parts() -> (
        tempfile::TempDir,
        Arc<StoreHandle>,
        SqlCoordinatorStore,
        SqlUnitStore,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let coords = SqlCoordinatorStore::new(Arc::clone(&handle), TenantId::default());
        let units = SqlUnitStore::new(Arc::clone(&handle), TenantId::default());
        (dir, handle, coords, units)
    }

    fn placed_on(daemon: &str) -> micold_core::coordination::placement::Candidate {
        micold_core::coordination::placement::Candidate {
            daemon: daemon.into(),
            healthy: true,
            current_version: true,
            headroom: true,
            load: 0,
            placements: ["r1".to_owned()].into(),
            clonable: Default::default(),
            git_author: Some(false),
        }
    }

    /// FR-012, SC-006: a daemon's room is its gate's cap less its live sessions, the units placed
    /// on it and the starts in flight, so two daemons share the starts and a full one is skipped.
    #[test]
    fn placement_reads_room_from_facts_units_and_held_reservations() {
        use micold_core::coordination::placement::choose_daemon;
        use micold_core::coordination::placement::PlacedRepository;
        use micold_core::fleet::facts::DaemonFacts;
        use micold_orchestrator::coordination::placing::apply_room;
        let (_dir, handle, coords, units) = one_repo_env_parts();
        let rs = reservations(&handle);
        let facts = |workers: u64| DaemonFacts {
            memory: None,
            live_workers: workers,
            live_coordinators: 0,
            worker_cap: Some(2),
            memory_floor_mib: None,
            load_limit: 4.0,
            load1: None,
            cores: 4,
            git_author: false,
            measured: Default::default(),
            worker: Default::default(),
        };
        let by_daemon = [("d1".to_owned(), facts(2)), ("d2".to_owned(), facts(0))].into();
        let repo = [PlacedRepository {
            id: "r1".into(),
            label: "api".into(),
            url: None,
        }];
        let mut cands = [placed_on("d1"), placed_on("d2")];
        apply_room(&mut cands, &by_daemon, &units, &rs, 10).unwrap();
        assert!(!cands[0].headroom, "d1 is at its cap");
        assert_eq!(choose_daemon(&cands, &repo), Ok(vec!["d2".to_owned()]));

        // Held reservations and recorded units take d2's slots too, and show as load.
        let me = coords
            .create(NewCoordinator::new("me", vec!["a".into()]).unwrap(), "t")
            .unwrap();
        units
            .start_unit(
                NewUnit::new("a", "w1", "d2")
                    .unwrap()
                    .for_coordinator(me.id.clone()),
            )
            .unwrap();
        rs.reserve("d2", "a / w2", 10).unwrap();
        let mut cands = [placed_on("d1"), placed_on("d2")];
        apply_room(&mut cands, &by_daemon, &units, &rs, 11).unwrap();
        assert_eq!(cands[1].load, 2, "one unit and one start in flight");
        assert!(!cands[1].headroom, "d2 is full once both count");
        // An unreported daemon reads as having room, its own gate being the check.
        let mut cands = [placed_on("d3")];
        apply_room(&mut cands, &Default::default(), &units, &rs, 11).unwrap();
        assert!(cands[0].headroom);
        // The reservation expires after 120 s.
        let mut cands = [placed_on("d2")];
        apply_room(&mut cands, &by_daemon, &units, &rs, 200).unwrap();
        assert_eq!(cands[0].load, 1);
        assert!(cands[0].headroom);
    }

    /// FR-097: a project named by identity, by name or by label is one project: one unit key, one
    /// stored unit, found by any spelling; the same branch cannot start twice. The harness is read
    /// once per start.
    #[test]
    fn a_project_is_one_unit_key_whichever_way_the_call_names_it() {
        use micold_core::coordination::placement::PlacedRepository;
        use micold_orchestrator::coordination::operations::create_worktree::{
            run as create_worktree, CallEnv,
        };
        let (_dir, handle, coords, units) = one_repo_env_parts();
        let rs = reservations(&handle);
        let identity = "remote:github.com/o/api";
        let me = coords
            .create(
                NewCoordinator::new("me", vec![identity.into()]).unwrap(),
                "t",
            )
            .unwrap();
        let ops = Ops(Default::default());
        let key = |p: &str| {
            (p == identity || p == "Shop" || p == "api").then(|| ProjectKey {
                identity: identity.into(),
                name: "api".into(),
            })
        };
        let repos = |_: &str| {
            vec![PlacedRepository {
                id: "r1".into(),
                label: "api".into(),
                url: None,
            }]
        };
        let reads = std::cell::Cell::new(0);
        let harness = |_: &str| {
            reads.set(reads.get() + 1);
            Some("api".to_owned())
        };
        let env = CallEnv {
            worker_model: Default::default(),
            coordinators: &coords,
            units: &units,
            reservations: &rs,
            ops: &ops,
            candidates: &[placed_on("d1")],
            project: &key,
            repositories: &repos,
            harness: &harness,
            access: &crate::coordinator_calls::with_all,
            warnings: None,
            now: 10,
        };
        let caller = CallerRole::Coordinator(me.id.clone());
        let made = create_worktree(
            &env,
            &caller,
            &format!(r#"{{"project":"{identity}","branch":"feat"}}"#),
        )
        .unwrap();
        assert_eq!(
            made, r#"{"ref":"api / feat"}"#,
            "named as the client shows it"
        );
        assert_eq!(reads.get(), 1, "the harness is read once per start");
        for spelling in ["api", "Shop"] {
            let again = create_worktree(
                &env,
                &caller,
                &format!(r#"{{"project":"{spelling}","branch":"feat"}}"#),
            )
            .unwrap_err();
            assert_eq!(again.code, "internal", "{spelling}: the same unit twice");
        }
        assert!(units.live_unit(identity, "feat").unwrap().is_some());
        assert!(units.live_unit("api", "feat").unwrap().is_none());
        let found = resolve_unit(&units, &caller, "get_session", "api / feat", &key).unwrap();
        assert_eq!(found.record.project, identity);
    }

    /// FR-013: an internal failure's detail is logged, never sent to the coordinator.
    #[test]
    fn an_internal_refusal_carries_a_fixed_message() {
        let error: micold_core::platform::protocol::messages::CoordinatorCallError =
            CallRefusal::Store("host local-1 timed out".into()).into();
        assert_eq!(error.code, "internal");
        assert!(!error.message.contains("local-1"), "{}", error.message);
        let cause = micold_orchestrator::coordination::start_flow::StartRefusal::Store(
            "host local-1 timed out".into(),
        )
        .cause();
        assert!(!cause.contains("local-1"), "{cause}");
    }

    /// A directory with one session in one worktree; records what it is asked.
    struct Dir {
        calls: std::sync::Mutex<Vec<String>>,
    }

    impl daemons::ListSessions for Dir {
        fn list(
            &self,
        ) -> futures_util::future::BoxFuture<
            '_,
            micold_core::platform::client_api::messages::Snapshot,
        > {
            use futures_util::FutureExt;
            let snapshot = serde_json::from_value(serde_json::json!({
                "epoch": 1, "seq": 1, "daemons": [], "projects": [],
                "locations": [{"id": "/d1/api/feat", "project_id": "p1", "name": "feat",
                               "branch": "feat", "is_default": false}],
                "sessions": [{"id": "s1", "location_id": "/d1/api/feat", "name": "w",
                              "kind": "structured", "state": "idle", "reachable": true}],
            }))
            .unwrap();
            async move { snapshot }.boxed()
        }
    }

    impl daemons::ReadSession for Dir {
        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
        ) -> futures_util::future::BoxFuture<
            'a,
            Result<
                Vec<micold_core::platform::client_api::messages::ContentEntry>,
                micold_orchestrator::fleet::directory::ApiError,
            >,
        > {
            use futures_util::FutureExt;
            async { Ok(Vec::new()) }.boxed()
        }
    }

    impl daemons::SendPrompt for Dir {
        fn send_prompt<'a>(
            &'a self,
            daemon: &'a str,
            session: &'a str,
            text: &'a str,
        ) -> futures_util::future::BoxFuture<
            'a,
            Result<(), micold_orchestrator::fleet::directory::ApiError>,
        > {
            use futures_util::FutureExt;
            self.calls
                .lock()
                .unwrap()
                .push(format!("prompt {daemon} {session} {text}"));
            async { Ok(()) }.boxed()
        }
    }

    impl daemons::PickModel for Dir {
        fn set_model<'a>(
            &'a self,
            daemon: &'a str,
            session: &'a str,
            model: Option<&'a str>,
        ) -> futures_util::future::BoxFuture<
            'a,
            Result<(), micold_orchestrator::fleet::directory::ApiError>,
        > {
            use futures_util::FutureExt;
            self.calls
                .lock()
                .unwrap()
                .push(format!("model {daemon} {session} {}", model.unwrap_or("")));
            async { Ok(()) }.boxed()
        }

        fn set_effort<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: Option<&'a str>,
        ) -> daemons::Answer<'a, ()> {
            unreachable!("no call names an effort")
        }
    }

    impl daemons::StartSession for Dir {
        fn start_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
        ) -> daemons::Answer<'a, &'static str> {
            unreachable!("no call starts a session")
        }
    }

    impl daemons::EndSession for Dir {
        fn end_session<'a>(
            &'a self,
            daemon: &'a str,
            session: &'a str,
        ) -> futures_util::future::BoxFuture<
            'a,
            Result<(), micold_orchestrator::fleet::directory::ApiError>,
        > {
            use futures_util::FutureExt;
            self.calls
                .lock()
                .unwrap()
                .push(format!("end {daemon} {session}"));
            async { Ok(()) }.boxed()
        }
    }

    impl daemons::RemoveWorktree for Dir {
        fn remove_worktree<'a>(
            &'a self,
            daemon: &'a str,
            project: &'a str,
            location: &'a str,
        ) -> futures_util::future::BoxFuture<
            'a,
            Result<(), micold_orchestrator::fleet::directory::ApiError>,
        > {
            use futures_util::FutureExt;
            self.calls
                .lock()
                .unwrap()
                .push(format!("rm {daemon} {project} {location}"));
            async { Ok(()) }.boxed()
        }
    }

    /// FR-010, FR-011, FR-013: the tools after `create_worktree` serve the caller's own units by
    /// ref over the directory, `neighbourhood` is project-less and lists selected repositories,
    /// another coordinator's unit and a worker are refused, and no result names a daemon.
    #[test]
    fn the_other_coordinator_tools_serve_own_units_and_refuse_the_rest() {
        use micold_orchestrator::coordination::coordinator_calls::{serve_tool, ToolEnv};
        use micold_orchestrator::coordination::operations::workers::ProjectFacts;
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let coords = SqlCoordinatorStore::new(Arc::clone(&handle), TenantId::default());
        let units = SqlUnitStore::new(Arc::clone(&handle), TenantId::default());
        let me = coords
            .create(NewCoordinator::new("me", vec!["a".into()]).unwrap(), "t")
            .unwrap();
        let other = coords
            .create(NewCoordinator::new("other", vec!["a".into()]).unwrap(), "t")
            .unwrap();
        units
            .start_unit(
                NewUnit::new("a", "feat", "d1")
                    .unwrap()
                    .for_coordinator(me.id.clone())
                    .with_session("s1"),
            )
            .unwrap();
        let stored = units.live_unit("a", "feat").unwrap().unwrap();
        assert_eq!(
            stored.session_id.as_deref(),
            Some("s1"),
            "session persisted"
        );
        let directory = Dir {
            calls: std::sync::Mutex::default(),
        };
        let projects = [ProjectFacts {
            name: "a".into(),
            identity: "a".into(),
            repositories: vec![("api".into(), Some("https://github.com/o/api".into()))],
        }];
        let env = ToolEnv {
            coordinators: &coords,
            units: &units,
            directory: &directory,
            projects: &projects,
            messages: None,
            lost: Default::default(),
            queue: None,
            outbox: None,
        };
        let mine = CallerRole::Coordinator(me.id.clone());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let call = |caller: CallerRole, tool: &'static str, args: &'static str| {
            serve_tool(&env, runtime.handle(), &caller, tool, args)
        };
        let hood = call(mine.clone(), "neighbourhood", "{}").unwrap();
        assert!(hood.contains(r#""project":null"#) && hood.contains("https://github.com/o/api"));
        let listed = call(mine.clone(), "list_sessions", "{}").unwrap();
        assert!(listed.contains(r#""ref":"a / feat""#) && listed.contains(r#""running":true"#));
        assert!(call(mine.clone(), "get_session", r#"{"ref":"a / feat"}"#).is_ok());
        assert!(call(mine.clone(), "read_session_output", r#"{"ref":"a / feat"}"#).is_ok());
        call(
            mine.clone(),
            "send_session_input",
            r#"{"ref":"a / feat","text":"go"}"#,
        )
        .unwrap();
        call(
            mine.clone(),
            "create_session",
            r#"{"ref":"a / feat","prompt":"build","model":"opus"}"#,
        )
        .unwrap();
        for result in [&hood, &listed] {
            assert!(!result.contains("d1"), "no daemon in {result}");
        }
        assert_eq!(
            call(
                CallerRole::Coordinator(other.id),
                "get_session",
                r#"{"ref":"a / feat"}"#
            )
            .unwrap_err()
            .code,
            "not_found"
        );
        assert_eq!(
            call(CallerRole::Worker, "get_session", r#"{"ref":"a / feat"}"#)
                .unwrap_err()
                .code,
            "not_found"
        );
        assert_eq!(
            call(
                CallerRole::Worker,
                "create_session",
                r#"{"ref":"a / feat"}"#
            )
            .unwrap_err()
            .code,
            "worker_create_session"
        );
        assert_eq!(
            call(mine.clone(), "send_session_input", r#"{"ref":"a / feat"}"#)
                .unwrap_err()
                .code,
            "invalid_argument"
        );
        call(mine, "delete_worktree", r#"{"ref":"a / feat"}"#).unwrap();
        assert!(
            units.live_unit("a", "feat").unwrap().is_none(),
            "the unit ended"
        );
        let log = directory.calls.lock().unwrap().join("|");
        assert_eq!(
            log,
            "prompt d1 s1 go|model d1 s1 opus|prompt d1 s1 build|end d1 s1|rm d1 p1 /d1/api/feat"
        );
    }
}
