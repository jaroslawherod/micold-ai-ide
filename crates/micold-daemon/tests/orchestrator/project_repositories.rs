//! A project's repositories in the store (#2778 M1, T007): migration 0021 on both dialects and the
//! repository requests' rules (FR-080, FR-081, FR-083, FR-084, FR-097).

use std::sync::Arc;

use micold_core::orchestrator::TenantId;
use micold_daemon::orchestrator::db::projects::{RepositoryChange, RowChange, SqlProjectStore};
use micold_daemon::orchestrator::db::StoreHandle;

/// Each configured dialect: SQLite always, PostgreSQL when a server is set.
fn handles() -> Vec<(&'static str, Arc<StoreHandle>, Box<dyn std::any::Any>)> {
    let dir = tempfile::tempdir().unwrap();
    let mut out: Vec<(&'static str, Arc<StoreHandle>, Box<dyn std::any::Any>)> = vec![(
        "sqlite",
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        Box::new(dir),
    )];
    if let Some(db) = super::store_support::PostgresDatabase::create() {
        let handle = db.open();
        out.push(("postgres", handle, Box::new(db)));
    }
    out
}

fn exec(handle: &StoreHandle, sql: &str) {
    let sql = sql.to_owned();
    let pool = handle.pool().clone();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async { sqlx::raw_sql(&sql).execute(&pool).await.unwrap() });
    })
    .join()
    .unwrap();
}

/// The data part of migration 0021 (its table and column already exist on an opened store).
fn migration_body(dialect: &str) -> String {
    let path = format!(
        "{}/migrations/{dialect}/0021_project_repositories.sql",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let start = text.find("INSERT INTO project_repositories").unwrap();
    text[start..].to_owned()
}

fn store(handle: &Arc<StoreHandle>) -> SqlProjectStore {
    SqlProjectStore::new(handle.clone(), TenantId::default())
}

fn repos(store: &SqlProjectStore, identity: &str) -> Vec<(String, String, Option<String>, bool)> {
    store
        .list()
        .unwrap()
        .into_iter()
        .find(|r| r.identity == identity)
        .unwrap()
        .repositories
        .into_iter()
        .map(|r| (r.id, r.label, r.url, r.harness))
        .collect()
}

#[test]
fn migration_0021_gives_every_project_one_harness_repository_and_a_second_run_changes_nothing() {
    for (dialect, handle, _keep) in handles() {
        let tenant = TenantId::default().as_str().to_owned();
        // A pre-0021 registry: two projects sharing one URL, one with no URL, one placed.
        exec(
            &handle,
            &format!(
                "INSERT INTO project_registry (tenant_id, identity, repository_url, default_branch, owner_user_id) VALUES \
                 ('{tenant}', 'example.invalid/acme/web', 'https://example.invalid/acme/Web.git', 'main', ''), \
                 ('{tenant}', 'override:web-fork', 'https://example.invalid/acme/Web.git', NULL, ''), \
                 ('{tenant}', 'override:Local', NULL, NULL, ''); \
                 INSERT INTO project_placements (tenant_id, identity, daemon_id, path, owner_user_id) VALUES \
                 ('{tenant}', 'override:Local', 'd1', '/w/local', '');"
            ),
        );
        let body = migration_body(dialect);
        exec(&handle, &body);
        let s = store(&handle);
        let url = Some("https://example.invalid/acme/Web.git".to_owned());
        let one =
            |label: &str, url: Option<String>| vec![("r1".to_owned(), label.to_owned(), url, true)];
        assert_eq!(
            repos(&s, "example.invalid/acme/web"),
            one("web", url.clone()),
            "{dialect}"
        );
        assert_eq!(
            repos(&s, "override:web-fork"),
            one("web", url),
            "{dialect}: shared URL kept"
        );
        assert_eq!(
            repos(&s, "override:Local"),
            one("local", None),
            "{dialect}: NULL URL"
        );
        let row = s
            .list()
            .unwrap()
            .into_iter()
            .find(|r| r.identity == "example.invalid/acme/web")
            .unwrap();
        assert_eq!(row.repositories[0].default_branch.as_deref(), Some("main"));
        let before = s.list().unwrap();
        exec(&handle, &body);
        assert_eq!(
            s.list().unwrap(),
            before,
            "{dialect}: second run changes nothing"
        );
    }
}

#[test]
fn repository_requests_refuse_with_their_code_and_keep_exactly_one_harness() {
    for (dialect, handle, _keep) in handles() {
        let s = store(&handle);
        let a = "example.invalid/acme/a";
        let change = RowChange {
            repository_url: Some("https://example.invalid/acme/a".into()),
            ..RowChange::default()
        };
        s.update(a, &change).unwrap();
        s.update(
            "example.invalid/acme/b",
            &RowChange {
                repository_url: Some("https://example.invalid/acme/b".into()),
                ..RowChange::default()
            },
        )
        .unwrap();
        let code = |c: RepositoryChange| c.code();
        assert_eq!(
            code(
                s.add_repository("nope", "https://example.invalid/x")
                    .unwrap()
            ),
            Some("unknown_project")
        );
        assert_eq!(
            code(s.add_repository(a, "not a url").unwrap()),
            Some("invalid_repository_url")
        );
        assert_eq!(
            code(
                s.add_repository(a, "https://example.invalid/acme/a")
                    .unwrap()
            ),
            Some("duplicate_repository")
        );
        assert_eq!(
            code(
                s.add_repository(a, "https://example.invalid/acme/b")
                    .unwrap()
            ),
            Some("repository_in_use")
        );
        assert_eq!(
            code(s.remove_repository(a, "r1").unwrap()),
            Some("last_repository")
        );
        assert_eq!(
            code(s.remove_repository(a, "r9").unwrap()),
            Some("unknown_repository")
        );
        assert_eq!(
            code(s.set_harness(a, "r9").unwrap()),
            Some("unknown_repository")
        );
        assert_eq!(repos(&s, a).len(), 1, "{dialect}: refusals changed nothing");

        let RepositoryChange::Done(after) = s
            .add_repository(a, "https://example.invalid/other/a.git")
            .unwrap()
        else {
            panic!("{dialect}: add refused");
        };
        assert_eq!(
            after
                .iter()
                .map(|r| (r.label.as_str(), r.harness))
                .collect::<Vec<_>>(),
            [("a", true), ("a-2", false)],
            "{dialect}: first added is harness, clash suffixed"
        );
        assert_eq!(
            code(s.remove_repository(a, "r1").unwrap()),
            Some("harness_repository")
        );
        assert!(matches!(
            s.set_harness(a, "r2").unwrap(),
            RepositoryChange::Done(_)
        ));
        assert_eq!(
            repos(&s, a).iter().map(|r| r.3).collect::<Vec<_>>(),
            [false, true],
            "{dialect}: exactly one harness"
        );
        assert!(matches!(
            s.remove_repository(a, "r1").unwrap(),
            RepositoryChange::Done(_)
        ));
        let left = repos(&s, a);
        assert_eq!(
            (left.len(), left[0].1.as_str(), left[0].3),
            (1, "a-2", true),
            "{dialect}"
        );
        // A placement made now is filed under the harness.
        s.ensure(a, "d1", "/w/a").unwrap();
        assert_eq!(
            code(s.remove_repository(a, "r2").unwrap()),
            Some("last_repository")
        );
    }
}

/// The `repository` column of each placement of `identity`, ordered by path.
fn placement_repositories(handle: &StoreHandle, identity: &str) -> Vec<(String, Option<String>)> {
    let pool = handle.pool().clone();
    let identity = identity.to_owned();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                sqlx::query_as::<_, (String, Option<String>)>(
                    "SELECT path, repository FROM project_placements WHERE identity = $1 \
                     ORDER BY path",
                )
                .bind(identity)
                .fetch_all(&pool)
                .await
                .unwrap()
            })
    })
    .join()
    .unwrap()
}

/// M1 review A followup, fixed before M2 placement reads them: a removed repository's id is never
/// given out again, its placements go with it, and a placement a daemon reports is filed under the
/// project's own repository (the registry URL's), not whichever repository is the harness now.
#[test]
fn repository_ids_are_never_reused_and_placements_follow_their_repository() {
    for (dialect, handle, _keep) in handles() {
        let s = store(&handle);
        let a = "example.invalid/acme/a";
        s.update(
            a,
            &RowChange {
                repository_url: Some("https://example.invalid/acme/a".into()),
                ..RowChange::default()
            },
        )
        .unwrap();
        let added = |url: &str| match s.add_repository(a, url).unwrap() {
            RepositoryChange::Done(after) => after.last().unwrap().id.clone(),
            other => panic!("{dialect}: add refused {other:?}"),
        };
        assert_eq!(added("https://example.invalid/acme/two"), "r2");
        exec(
            &handle,
            &format!(
                "INSERT INTO project_placements (tenant_id, identity, daemon_id, path, owner_user_id, repository) \
                 VALUES ('{}', '{a}', 'd1', '/w/two', '', 'r2')",
                TenantId::default().as_str()
            ),
        );
        assert!(matches!(
            s.remove_repository(a, "r2").unwrap(),
            RepositoryChange::Done(_)
        ));
        assert_eq!(
            placement_repositories(&handle, a),
            [],
            "{dialect}: the removed repository's placements went with it"
        );
        assert_eq!(
            added("https://example.invalid/acme/three"),
            "r3",
            "{dialect}: a removed id is not given out again"
        );
        assert!(matches!(
            s.set_harness(a, "r3").unwrap(),
            RepositoryChange::Done(_)
        ));
        s.ensure(a, "d1", "/w/a").unwrap();
        assert_eq!(
            placement_repositories(&handle, a),
            [("/w/a".to_owned(), Some("r1".to_owned()))],
            "{dialect}: a reported checkout is the project's own repository, not the harness"
        );
    }
}
