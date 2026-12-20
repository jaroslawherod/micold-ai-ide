//! The start flow's store (#2778 M2, T026): migration 0022 in both dialects, placement
//! reservations (120 s bound, released on failure, cleared by a restart) and the token each
//! repository of a project is reached with (FR-082). The workspace and `CoordinatorCall` cases
//! follow with `start_flow.rs` and `coordinator_calls.rs` (T029, T031).

use std::sync::Arc;

use micold_core::orchestrator::TenantId;
use micold_core::protocol::messages::SecretText;
use micold_daemon::orchestrator::db::reservations::{
    Reserve, SqlReservationStore, RESERVATION_SECS,
};
use micold_daemon::orchestrator::db::StoreHandle;
use micold_daemon::orchestrator::tokens::{ChosenToken, TokenService};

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
             (tenant_id, id, daemon_id, unit_key, created_at, expires_at) \
             VALUES ('t', 'r1', 'd1', 'c/p/w', 1, 121)",
        )
        .unwrap_or_else(|e| panic!("{dialect}: reservation: {e}"));
        assert!(
            exec(
                &handle,
                "INSERT INTO placement_reservations \
                 (tenant_id, id, daemon_id, unit_key, created_at, expires_at) \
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
    let clock: Arc<dyn micold_daemon::orchestrator::Clock> = super::support::TestClock::new(1);
    TokenService::open(Arc::clone(&handle), dir.path(), clock).unwrap();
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
    let clock: Arc<dyn micold_daemon::orchestrator::Clock> = super::support::TestClock::new(1);
    let service = TokenService::open(
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        dir.path(),
        clock,
    )
    .unwrap();
    let pat = |v: &str| SecretText::new(format!("github_pat_{v}"));
    service.add("t", "acme", &pat("A"), Some("acme")).unwrap();
    service.add("t", "web1", &pat("W1"), Some("webco")).unwrap();
    let rows = service.add("t", "web2", &pat("W2"), Some("webco")).unwrap();
    let mapped = rows.iter().find(|r| r.name == "web1").unwrap().id.clone();
    let project = "remote:github.com/acme/api";
    let resolve = |url: Option<&str>| chosen(service.resolve_for_repository(project, url).unwrap());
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
    service.map("t", project, Some(&mapped)).unwrap();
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
    use micold_core::orchestrator::workspace::Warning;
    use micold_daemon::orchestrator::workspace_warnings::WorkspaceWarnings;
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
