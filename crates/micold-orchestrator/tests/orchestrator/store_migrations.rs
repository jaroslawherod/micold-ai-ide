//! ci-reads: no test files
//!
//! The SQL store's schema and handle (#1948, FR-003, FR-007): opening a SQLite file creates it
//! owner-only, applies `0001_orchestrator_schema` once, turns WAL and foreign keys on, and never
//! panics inside an async runtime.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::Arc;

use micold_core::access::auth::{AuthStore as _, Role};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::{RegistryStore as _, SchemaError, StoreError};
use micold_orchestrator::access::auth_store::SqlAuthStore;
use micold_orchestrator::fleet::registry_store::SqlRegistryStore;
use micold_orchestrator::platform::store::StoreHandle;

use super::store_suite::new_user;
use crate::ws_support::seed_database;

fn scalar_text(handle: &StoreHandle, sql: &'static str) -> String {
    handle
        .block_on(async {
            sqlx::query_scalar::<_, String>(sql)
                .fetch_one(handle.pool())
                .await
        })
        .unwrap()
        .unwrap()
}

fn scalar_int(handle: &StoreHandle, sql: &'static str) -> i64 {
    handle
        .block_on(async {
            sqlx::query_scalar::<_, i64>(sql)
                .fetch_one(handle.pool())
                .await
        })
        .unwrap()
        .unwrap()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn opening_an_empty_path_creates_the_owner_only_file_and_the_v1_schema() {
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let file = dir.path().join("orchestrator").join("orchestrator.db");
    assert!(file.is_file(), "the database file exists");
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(&dir.path().join("orchestrator")), 0o700);
    assert_eq!(
        scalar_int(&handle, "SELECT version FROM _sqlx_migrations"),
        1
    );
    assert_eq!(
        scalar_text(&handle, "SELECT description FROM _sqlx_migrations"),
        "orchestrator schema"
    );
    assert_eq!(scalar_text(&handle, "PRAGMA journal_mode"), "wal");
    assert_eq!(scalar_int(&handle, "PRAGMA foreign_keys"), 1);
}

#[test]
fn a_second_open_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    {
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        handle
            .block_on(async {
                sqlx::query(
                    "INSERT INTO daemons (tenant_id, id, kind, name, protocol_version, capabilities, health, last_seen, owner_user_id) \
                     VALUES ('default','a','host','a',81,'[]','online',1,'unowned')",
                )
                .execute(handle.pool())
                .await
            })
            .unwrap()
            .unwrap();
    }
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    assert_eq!(
        scalar_int(&handle, "SELECT count(*) FROM _sqlx_migrations"),
        newest_shipped("sqlite")
    );
    assert_eq!(
        scalar_int(&handle, "SELECT count(*) FROM daemons"),
        1,
        "no row lost"
    );
}

/// #3430: a test's orchestrator starts on a database that has this build's schema already, so the
/// orchestrators of tests that run side by side do not all apply the migrations at once.
#[test]
fn a_seeded_database_has_the_schema_and_an_earlier_one_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    seed_database(dir.path());
    let file = dir.path().join("orchestrator").join("orchestrator.db");
    assert!(file.is_file(), "the database is there before it is opened");
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    assert_eq!(
        scalar_int(&handle, "SELECT count(*) FROM _sqlx_migrations"),
        newest_shipped("sqlite")
    );
    drop(handle);

    std::fs::write(&file, "an earlier orchestrator's").unwrap();
    seed_database(dir.path());
    assert_eq!(std::fs::read(&file).unwrap(), b"an earlier orchestrator's");
}

#[test]
fn no_migration_has_a_down_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut seen = 0;
    for dialect in std::fs::read_dir(&root).unwrap() {
        for file in std::fs::read_dir(dialect.unwrap().path()).unwrap() {
            let name = file.unwrap().file_name().to_string_lossy().into_owned();
            assert!(
                !name.ends_with(".down.sql"),
                "forward only (FR-003): {name}"
            );
            seen += 1;
        }
    }
    assert!(seen > 0, "the migrations directory is not empty");
}

#[tokio::test]
async fn opening_inside_a_runtime_is_unavailable_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = StoreHandle::open_sqlite(dir.path());
    assert!(
        matches!(outcome, Err(StoreError::Unavailable { .. })),
        "got {:?}",
        outcome.map(|_| ())
    );
}

#[tokio::test]
async fn dropping_the_last_handle_inside_a_runtime_does_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    let handle = tokio::task::spawn_blocking(move || StoreHandle::open_sqlite(&path).unwrap())
        .await
        .unwrap();
    drop(handle);
}

#[test]
fn a_directory_with_a_space_and_non_ascii_letters_opens() {
    let dir = tempfile::tempdir().unwrap();
    let odd = dir.path().join("jos\u{e9} data?x#y");
    let handle = StoreHandle::open_sqlite(&odd).unwrap();
    assert_eq!(
        scalar_int(&handle, "SELECT count(*) FROM _sqlx_migrations"),
        newest_shipped("sqlite")
    );
    assert!(odd.join("orchestrator").join("orchestrator.db").is_file());
}

#[test]
fn an_existing_loose_file_is_tightened_to_owner_only() {
    let dir = tempfile::tempdir().unwrap();
    drop(StoreHandle::open_sqlite(dir.path()).unwrap());
    let file = dir.path().join("orchestrator").join("orchestrator.db");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let _handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    assert_eq!(mode(&file), 0o600);
}

fn exec(handle: &StoreHandle, sql: &'static str) -> Result<(), sqlx::Error> {
    handle
        .block_on(async { sqlx::query(sql).execute(handle.pool()).await.map(drop) })
        .unwrap()
}

fn db_file(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("orchestrator").join("orchestrator.db")
}

#[test]
fn a_recorded_migration_whose_checksum_changed_is_a_named_schema_error() {
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    exec(&handle, "UPDATE _sqlx_migrations SET checksum = x'00'").unwrap();
    drop(handle);
    match StoreHandle::open_sqlite(dir.path()) {
        Err(StoreError::Schema(SchemaError::ChecksumChanged {
            version,
            description,
        })) => {
            assert_eq!(version, 1);
            assert_eq!(description, "orchestrator schema");
        }
        other => panic!("got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_file_that_is_not_a_database_is_unavailable_and_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("orchestrator")).unwrap();
    std::fs::write(
        db_file(dir.path()),
        b"this is definitely not a sqlite database file, just text padding it past the header",
    )
    .unwrap();
    match StoreHandle::open_sqlite(dir.path()) {
        Err(StoreError::Unavailable { target, reason }) => {
            assert!(target.ends_with("orchestrator.db"), "target: {target}");
            assert!(reason.contains("file is not a database"), "{reason}");
            assert!(!reason.contains("sqlite://"), "no URL: {reason}");
        }
        other => panic!("got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_directory_where_the_file_belongs_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(db_file(dir.path())).unwrap();
    assert!(matches!(
        StoreHandle::open_sqlite(dir.path()),
        Err(StoreError::Unavailable { .. })
    ));
}

#[test]
fn a_data_dir_that_is_a_regular_file_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let not_a_dir = dir.path().join("plain");
    std::fs::write(&not_a_dir, b"x").unwrap();
    assert!(matches!(
        StoreHandle::open_sqlite(&not_a_dir),
        Err(StoreError::Unavailable { .. })
    ));
}

#[test]
fn a_violated_constraint_is_refused_and_a_lost_table_is_unavailable_naming_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let auth = SqlAuthStore::new(Arc::clone(&handle), TenantId::default());
    let user = new_user("u1", Role::Viewer);
    auth.create_user(&user).unwrap();
    assert!(matches!(
        auth.create_user(&user),
        Err(StoreError::Refused { .. })
    ));
    exec(&handle, "DROP TABLE users").unwrap();
    match auth.users() {
        Err(StoreError::Unavailable { target, .. }) => assert_eq!(target, handle.target()),
        other => panic!("got {other:?}"),
    }
}

/// #2492, FR-008: a row a daemon of a removed runtime left behind loads, and is saved with its kind.
#[test]
fn a_row_of_a_removed_runtime_loads_and_keeps_its_kind() {
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let registry = SqlRegistryStore::new(Arc::clone(&handle));
    exec(
        &handle,
        "INSERT INTO daemons (tenant_id, id, kind, name, protocol_version, capabilities, health, last_seen, owner_user_id) \
         VALUES ('default','a','host','a',81,'[]','offline',1,'unowned')",
    )
    .unwrap();
    for _ in 0..2 {
        let records = registry.load().unwrap();
        assert_eq!(serde_json::to_value(&records[0].kind).unwrap(), "host");
        registry.save(&records).unwrap();
    }
}

#[test]
fn a_registry_over_a_dropped_table_is_unavailable_and_a_bad_row_is_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let registry = SqlRegistryStore::new(Arc::clone(&handle));
    exec(
        &handle,
        "INSERT INTO daemons (tenant_id, id, kind, name, protocol_version, capabilities, health, last_seen, owner_user_id) \
         VALUES ('default','a','kubernetes','a',81,'not-json','online',1,'unowned')",
    )
    .unwrap();
    match registry.load() {
        Err(StoreError::Corrupt { path, reason }) => {
            assert!(path.ends_with("orchestrator.db"));
            assert!(reason.contains("capabilities"), "reason: {reason}");
        }
        other => panic!("got {other:?}"),
    }
    exec(&handle, "DROP TABLE daemons").unwrap();
    assert!(matches!(
        registry.load(),
        Err(StoreError::Unavailable { .. })
    ));
}

fn shipped_migrations(dialect: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("migrations")
        .join(dialect)
}

fn migration_names(dialect: &str) -> Vec<String> {
    let dir = shipped_migrations(dialect);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|f| f.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn both_dialects_list_the_same_versions_and_descriptions() {
    let sqlite = migration_names("sqlite");
    assert!(!sqlite.is_empty());
    assert_eq!(migration_names("postgres"), sqlite);
}

#[test]
fn an_unreachable_postgres_server_is_unavailable_naming_host_and_port_not_the_password() {
    // Port 1 on loopback refuses at once.
    let outcome = StoreHandle::open_postgres(
        "postgres://micold:s3cr3t-pw@127.0.0.1:1/orchestrator",
        None,
        2,
    );
    match outcome {
        Err(error @ StoreError::Unavailable { .. }) => {
            let StoreError::Unavailable { target, reason } = &error else {
                unreachable!()
            };
            assert_eq!(target, "127.0.0.1:1");
            assert_eq!(
                reason,
                "pool timed out while waiting for an open connection"
            );
            let text = error.to_string();
            assert!(text.contains("127.0.0.1:1"), "{text}");
            assert!(!text.contains("s3cr3t-pw"), "password leaked: {text}");
            assert!(!text.contains("postgres://"), "URL leaked: {text}");
        }
        other => panic!("got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_url_that_does_not_parse_is_unavailable_and_does_not_echo_it() {
    match StoreHandle::open_postgres("postgres://micold:s3cr3t-pw@[bad/x", None, 2) {
        Err(error @ StoreError::Unavailable { .. }) => {
            assert!(!error.to_string().contains("s3cr3t-pw"), "{error}");
        }
        other => panic!("got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_missing_ca_file_is_unavailable() {
    let missing = Path::new("/nonexistent/micold-ca.pem");
    let outcome =
        StoreHandle::open_postgres("postgres://micold:pw@127.0.0.1:1/db", Some(missing), 2);
    match outcome {
        Err(StoreError::Unavailable { reason, .. }) => assert_eq!(
            reason,
            "database.ca_file /nonexistent/micold-ca.pem is not a file"
        ),
        other => panic!("got {:?}", other.map(|_| ())),
    }
}

#[test]
#[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
fn opening_postgres_applies_the_v1_schema_once() {
    let Some(db) = super::store_support::PostgresDatabase::create() else {
        return;
    };
    drop(db.open());
    let handle = db.open();
    assert_eq!(
        scalar_int(&handle, "SELECT count(*) FROM _sqlx_migrations"),
        newest_shipped("postgres")
    );
    assert_eq!(
        scalar_text(&handle, "SELECT description FROM _sqlx_migrations"),
        "orchestrator schema"
    );
    // The target is the server's `host:port`, as the test URL names it.
    let authority = db
        .url
        .split_once('@')
        .and_then(|(_, rest)| rest.split('/').next())
        .unwrap();
    assert_eq!(handle.target(), authority);
}

#[test]
fn a_present_ca_file_asks_for_verify_full_and_still_reports_an_unreachable_server() {
    let dir = tempfile::tempdir().unwrap();
    let ca = dir.path().join("ca.pem");
    std::fs::write(&ca, b"not checked before the connection").unwrap();
    match StoreHandle::open_postgres("postgres://micold:pw-9x@127.0.0.1:1/db", Some(&ca), 0) {
        Err(error @ StoreError::Unavailable { .. }) => {
            assert!(error.to_string().contains("127.0.0.1:1"), "{error}");
            assert!(!error.to_string().contains("pw-9x"), "{error}");
        }
        other => panic!("got {:?}", other.map(|_| ())),
    }
}

// ---- M5: migration safety (FR-003, FR-004, FR-005, FR-013, SC-002) ----

use micold_orchestrator::platform::migrate;
use sqlx::AnyPool;

/// The database a migration case runs on: a SQLite file or a fresh PostgreSQL database.
pub(super) enum Target {
    Sqlite(tempfile::TempDir),
    Postgres(super::store_support::PostgresDatabase),
}

impl Target {
    fn sqlite() -> Self {
        Self::Sqlite(tempfile::tempdir().unwrap())
    }

    /// `None` when no PostgreSQL server is configured (the case is skipped).
    fn postgres() -> Option<Self> {
        super::store_support::PostgresDatabase::create().map(Self::Postgres)
    }

    pub(super) fn open(&self) -> Result<Arc<StoreHandle>, StoreError> {
        match self {
            Self::Sqlite(dir) => StoreHandle::open_sqlite(dir.path()),
            Self::Postgres(db) => StoreHandle::open_postgres(&db.url, None, 4),
        }
    }

    fn dialect(&self) -> &'static str {
        match self {
            Self::Sqlite(_) => "sqlite",
            Self::Postgres(_) => "postgres",
        }
    }

    /// A one-byte blob literal in the dialect.
    fn one_byte(&self) -> &'static str {
        match self {
            Self::Sqlite(_) => "x'00'",
            Self::Postgres(_) => "'\\x00'::bytea",
        }
    }

    fn url(&self) -> String {
        match self {
            Self::Sqlite(dir) => {
                let file = db_file(dir.path());
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                format!("sqlite://{}?mode=rwc", file.display())
            }
            Self::Postgres(db) => db.url.clone(),
        }
    }

    /// Run `work` on a pool of the database's own, outside any store.
    fn with_pool<T, F: std::future::Future<Output = T>>(
        &self,
        work: impl FnOnce(AnyPool) -> F,
    ) -> T {
        sqlx::any::install_default_drivers();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let url = self.url();
        let sqlite = matches!(self, Self::Sqlite(_));
        rt.block_on(async move {
            let pool = sqlx::any::AnyPoolOptions::new()
                .max_connections(1)
                // A temporary database needs no durability (#3440): at SQLite's default each
                // statement syncs several times, and on a slow disk one test took minutes.
                .after_connect(move |conn, _meta| {
                    Box::pin(async move {
                        if sqlite {
                            sqlx::Executor::execute(conn, "PRAGMA synchronous = OFF").await?;
                        }
                        Ok(())
                    })
                })
                .connect(&url)
                .await
                .unwrap();
            let out = work(pool.clone()).await;
            pool.close().await;
            out
        })
    }

    pub(super) fn execute(&self, sql: &str) {
        let sql = sql.to_owned();
        self.with_pool(|pool| async move {
            sqlx::raw_sql(&sql).execute(&pool).await.unwrap();
        });
    }

    fn int(&self, sql: &str) -> i64 {
        let sql = sql.to_owned();
        self.with_pool(|pool| async move {
            sqlx::query_scalar::<_, i64>(&sql)
                .fetch_one(&pool)
                .await
                .unwrap()
        })
    }

    fn versions(&self) -> Vec<i64> {
        self.with_pool(|pool| async move {
            sqlx::query_scalar::<_, i64>("SELECT version FROM _sqlx_migrations ORDER BY version")
                .fetch_all(&pool)
                .await
                .unwrap()
        })
    }

    /// `(name, row count)` of every table but sqlx's own, sorted by name.
    fn table_counts(&self) -> Vec<(String, i64)> {
        let list = match self {
            Self::Sqlite(_) => {
                "SELECT name FROM sqlite_master WHERE type = 'table' \
                 AND name NOT LIKE 'sqlite_%' AND name <> '_sqlx_migrations' ORDER BY name"
            }
            Self::Postgres(_) => {
                "SELECT table_name::text FROM information_schema.tables \
                 WHERE table_schema = current_schema() AND table_name <> '_sqlx_migrations' \
                 ORDER BY table_name"
            }
        };
        self.with_pool(|pool| async move {
            let names = sqlx::query_scalar::<_, String>(list)
                .fetch_all(&pool)
                .await
                .unwrap();
            let mut out = Vec::new();
            for name in names {
                let count = sqlx::query_scalar::<_, i64>(&format!("SELECT count(*) FROM {name}"))
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                out.push((name, count));
            }
            out
        })
    }

    /// Apply the migrations in `dir` with the store's own `run_forward`.
    fn run_migrations(&self, dir: &Path) -> Result<(), StoreError> {
        let dir = dir.to_owned();
        self.with_pool(|pool| async move {
            let migrator: &'static sqlx::migrate::Migrator =
                Box::leak(Box::new(sqlx::migrate::Migrator::new(dir).await.unwrap()));
            migrate::run_forward(migrator, &pool).await
        })
    }

    /// What a refused open must leave alone: the SQLite file's SHA-256, or the PostgreSQL
    /// migration rows and table counts.
    fn fingerprint(&self) -> String {
        match self {
            Self::Sqlite(dir) => {
                use sha2::Digest as _;
                let file = db_file(dir.path());
                let bytes = std::fs::read(&file).unwrap();
                let mut files: Vec<_> = std::fs::read_dir(file.parent().unwrap())
                    .unwrap()
                    .map(|f| f.unwrap().file_name())
                    .collect();
                files.sort();
                format!("{:x} {files:?}", sha2::Sha256::digest(bytes))
            }
            Self::Postgres(_) => {
                let rows = self.with_pool(|pool| async move {
                    sqlx::query_as::<_, (i64, String, Vec<u8>)>(
                        "SELECT version, description, checksum FROM _sqlx_migrations ORDER BY version",
                    )
                    .fetch_all(&pool)
                    .await
                    .unwrap()
                });
                format!("{rows:?} {:?}", self.table_counts())
            }
        }
    }
}

/// A directory holding the first `n` shipped migrations of `dialect` and then `extra`.
fn migration_dir(dialect: &str, n: usize, extra: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in migration_names(dialect).into_iter().take(n) {
        std::fs::copy(
            shipped_migrations(dialect).join(&name),
            dir.path().join(&name),
        )
        .unwrap();
    }
    for (name, sql) in extra {
        std::fs::write(dir.path().join(name), sql).unwrap();
    }
    dir
}

/// Each dialect's database as version `version` left it, holding that version's fixture.
pub(super) fn seeded_at(version: &str) -> Vec<Target> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orchestrator");
    targets()
        .into_iter()
        .inspect(|target| {
            let names = migration_names(target.dialect());
            let last = names.iter().position(|n| n.starts_with(version)).unwrap();
            target
                .run_migrations(migration_dir(target.dialect(), last + 1, &[]).path())
                .unwrap();
            let seed = fixtures
                .join(target.dialect())
                .join(format!("v{version}.sql"));
            target.execute(&std::fs::read_to_string(seed).unwrap());
        })
        .collect()
}

fn targets() -> Vec<Target> {
    let mut out = vec![Target::sqlite()];
    out.extend(Target::postgres());
    out
}

fn newest_shipped(dialect: &str) -> i64 {
    let migrator = match dialect {
        "sqlite" => &migrate::MIGRATOR,
        _ => &migrate::POSTGRES_MIGRATOR,
    };
    migrator.migrations.last().unwrap().version
}

#[test]
fn a_newer_database_is_refused_naming_both_versions_and_left_unchanged() {
    for target in targets() {
        drop(target.open().unwrap());
        target.execute(&format!(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES (999, 'from the future', TRUE, {}, 0)",
            target.one_byte()
        ));
        let before = target.fingerprint();
        match target.open() {
            Err(StoreError::Schema(error @ SchemaError::DatabaseNewer { .. })) => {
                assert_eq!(
                    error,
                    SchemaError::DatabaseNewer {
                        database: 999,
                        build: newest_shipped(target.dialect()),
                    },
                    "{}",
                    target.dialect()
                );
                let text = error.to_string();
                assert_eq!(
                    text,
                    format!(
                        "database schema version 999 is newer than this build's {}",
                        newest_shipped(target.dialect())
                    )
                );
            }
            other => panic!("{}: got {:?}", target.dialect(), other.map(|_| ())),
        }
        assert_eq!(
            target.fingerprint(),
            before,
            "{}: unchanged",
            target.dialect()
        );
    }
}

#[test]
fn an_older_database_applies_the_missing_migrations_in_order() {
    for target in targets() {
        let dialect = target.dialect();
        target
            .run_migrations(migration_dir(dialect, 1, &[]).path())
            .unwrap();
        assert_eq!(target.versions(), vec![1]);
        let later = migration_dir(
            dialect,
            1,
            &[
                ("0002_second.sql", "CREATE TABLE second (a BIGINT);"),
                (
                    "0003_third.sql",
                    "INSERT INTO second (a) SELECT count(*) FROM _sqlx_migrations;",
                ),
            ],
        );
        target.run_migrations(later.path()).unwrap();
        assert_eq!(target.versions(), vec![1, 2, 3], "{dialect}");
        // 0003 ran after 0002 was recorded: it saw two rows.
        assert_eq!(target.int("SELECT a FROM second"), 2, "{dialect}");
    }
}

#[test]
fn an_edited_migration_is_refused_naming_version_and_description() {
    for target in targets() {
        drop(target.open().unwrap());
        target.execute(&format!(
            "UPDATE _sqlx_migrations SET checksum = {} WHERE version = 1",
            target.one_byte()
        ));
        match target.open() {
            Err(StoreError::Schema(error @ SchemaError::ChecksumChanged { .. })) => {
                assert_eq!(
                    error.to_string(),
                    "migration 1 orchestrator schema was edited after it was applied",
                    "{}",
                    target.dialect()
                );
            }
            other => panic!("{}: got {:?}", target.dialect(), other.map(|_| ())),
        }
    }
}

#[test]
fn a_migration_that_fails_half_way_leaves_the_previous_version() {
    for target in targets() {
        let dialect = target.dialect();
        drop(target.open().unwrap());
        let broken = migration_dir(
            dialect,
            usize::MAX,
            &[(
                "0099_half_way.sql",
                "CREATE TABLE half_way (a BIGINT); INSERT INTO no_such_table VALUES (1);",
            )],
        );
        match target.run_migrations(broken.path()) {
            Err(StoreError::Schema(SchemaError::Failed { version, reason })) => {
                assert_eq!(version, 99, "{dialect}");
                assert!(reason.contains("no_such_table"), "{dialect}: {reason}");
            }
            other => panic!("{dialect}: got {other:?}"),
        }
        let shipped: Vec<i64> = (1..=newest_shipped(dialect)).collect();
        assert_eq!(target.versions(), shipped, "{dialect}");
        assert!(
            target
                .table_counts()
                .iter()
                .all(|(name, _)| name != "half_way"),
            "{dialect}: the half-way table was rolled back"
        );
    }
}

#[test]
fn two_starters_on_one_database_apply_each_migration_once() {
    for target in targets() {
        let target = Arc::new(target);
        let starters: Vec<_> = (0..2)
            .map(|_| {
                let target = Arc::clone(&target);
                std::thread::spawn(move || target.open().map(drop))
            })
            .collect();
        for starter in starters {
            starter.join().unwrap().unwrap();
        }
        assert_eq!(
            target.versions(),
            (1..=newest_shipped(target.dialect())).collect::<Vec<_>>(),
            "{}",
            target.dialect()
        );
    }
}

/// Run a migrator of every shipped SQLite migration through `run_forward_with` with an attempt
/// that loses the race (`error`) `migrations + extra` times before it succeeds: the attempts made,
/// the migration count and whether the run succeeded.
async fn attempts_after(extra: usize, error: fn() -> sqlx::Error) -> (usize, usize, bool) {
    let dir = migration_dir("sqlite", usize::MAX, &[]);
    let migrator = sqlx::migrate::Migrator::new(dir.path()).await.unwrap();
    let migrations = migrator.migrations.len();
    let losses = migrations + extra;
    let attempts = std::cell::Cell::new(0_usize);
    let result = migrate::run_forward_with(&migrator, || {
        attempts.set(attempts.get() + 1);
        let lost = attempts.get() <= losses;
        async move {
            if lost {
                Err(sqlx::migrate::MigrateError::Execute(error()))
            } else {
                Ok(())
            }
        }
    })
    .await;
    (attempts.get(), migrations, result.is_ok())
}

fn lost_race() -> sqlx::Error {
    sqlx::Error::Protocol("table users already exists".into())
}

/// One retry per migration and one more: losing that many times still finishes, on the attempt
/// after them.
#[tokio::test]
async fn a_starter_that_loses_the_race_once_per_migration_and_once_more_still_finishes() {
    let (attempts, migrations, ok) = attempts_after(1, lost_race).await;
    assert_eq!((attempts, ok), (migrations + 2, true));
}

#[tokio::test]
async fn a_starter_that_keeps_losing_the_race_gives_up_after_one_retry_per_migration_and_one() {
    let (attempts, migrations, ok) = attempts_after(2, lost_race).await;
    assert_eq!((attempts, ok), (migrations + 2, false));
}

/// A migration written `IF NOT EXISTS` runs again cleanly on the loser of the race, which then
/// fails only on recording the version the winner already recorded.
#[tokio::test]
async fn a_starter_that_records_a_version_the_other_already_recorded_retries() {
    let recorded = || {
        sqlx::Error::Protocol(
            "error returned from database: (code: 1555) UNIQUE constraint failed: _sqlx_migrations.version"
                .into(),
        )
    };
    let (attempts, migrations, ok) = attempts_after(1, recorded).await;
    assert_eq!((attempts, ok), (migrations + 2, true));
}

#[tokio::test]
async fn a_violated_constraint_outside_the_migrations_table_is_not_retried() {
    let other = || sqlx::Error::Protocol("UNIQUE constraint failed: units.id".into());
    let (attempts, _, ok) = attempts_after(5, other).await;
    assert_eq!((attempts, ok), (1, false));
}

#[tokio::test]
async fn an_error_that_is_not_a_lost_race_is_not_retried() {
    let other = || sqlx::Error::Protocol("syntax error near FROM".into());
    let (attempts, _, ok) = attempts_after(5, other).await;
    assert_eq!((attempts, ok), (1, false));
}

/// FR-013: a database built at each shipped version N, seeded with `vNNNN.sql`, upgrades to the
/// newest with its data intact.
#[test]
fn every_shipped_version_upgrades_to_the_newest_with_its_data_intact() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("orchestrator");
    for dialect in ["sqlite", "postgres"] {
        for (index, name) in migration_names(dialect).iter().enumerate() {
            let version = name.split('_').next().unwrap();
            let fixture = fixtures.join(dialect).join(format!("v{version}.sql"));
            assert!(
                fixture.is_file(),
                "{dialect} migration {name} has no fixture {}",
                fixture.display()
            );
            let target = match dialect {
                "sqlite" => Target::sqlite(),
                _ => match Target::postgres() {
                    Some(target) => target,
                    None => continue,
                },
            };
            target
                .run_migrations(migration_dir(dialect, index + 1, &[]).path())
                .unwrap();
            target.execute(&std::fs::read_to_string(&fixture).unwrap());
            let seeded = target.table_counts();
            assert!(
                seeded.iter().all(|(_, count)| *count > 0),
                "{}: a table without a row: {seeded:?}",
                fixture.display()
            );
            drop(target.open().unwrap());
            let upgraded = target.table_counts();
            for (table, count) in &seeded {
                assert!(
                    upgraded.contains(&(table.clone(), *count)),
                    "{dialect} v{version}: {table} lost rows: {upgraded:?}"
                );
            }
            assert_eq!(
                target.int("SELECT max(version) FROM _sqlx_migrations"),
                newest_shipped(target.dialect())
            );
        }
    }
}

/// #3032: upgrading a version 57 database frees the name of every removed coordinator, and of no
/// other.
#[test]
fn the_removed_name_migration_frees_the_names_of_removed_coordinators() {
    for dialect in ["sqlite", "postgres"] {
        let target = match dialect {
            "sqlite" => Target::sqlite(),
            _ => match Target::postgres() {
                Some(target) => target,
                None => continue,
            },
        };
        let before = migration_names(dialect)
            .iter()
            .position(|n| n.starts_with("0059_"))
            .unwrap();
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        for (id, name, state) in [("c1", "gone", "removed"), ("c2", "kept", "running")] {
            target.execute(&format!(
                "INSERT INTO coordinators (tenant_id, id, name, created_at) \
                 VALUES ('default','{id}','{name}',1); \
                 INSERT INTO coordinator_runtime (tenant_id, coordinator_id, placement, state, \
                 attempts, series_started_at, updated_at) VALUES \
                 ('default','{id}','none','{state}',0,1,7);"
            ));
        }
        drop(target.open().unwrap());

        let removed = "SELECT count(*) FROM coordinators WHERE removed_at IS NOT NULL";
        assert_eq!(target.int(removed), 1, "{dialect}");
        target.execute(
            "INSERT INTO coordinators (tenant_id, id, name, created_at) \
             VALUES ('default','c3','gone',8);",
        );
        assert_eq!(
            target.int("SELECT removed_at FROM coordinators WHERE id = 'c1'"),
            7,
            "{dialect}"
        );
    }
}

/// #3499: the upgrade takes a project that merges without approval as set by an owner, since the
/// default is "required"; one at "required" reads as the global default.
#[test]
fn the_approval_set_migration_marks_the_projects_that_merge_without_approval() {
    for dialect in ["sqlite", "postgres"] {
        let target = match dialect {
            "sqlite" => Target::sqlite(),
            _ => match Target::postgres() {
                Some(target) => target,
                None => continue,
            },
        };
        let before = migration_names(dialect)
            .iter()
            .position(|n| n.starts_with("0062_"))
            .unwrap();
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        for (identity, required) in [("off", 0), ("on", 1)] {
            target.execute(&format!(
                "INSERT INTO project_registry (tenant_id, identity, owner_user_id, \
                 require_approval) VALUES ('default','{identity}','u1',{required});"
            ));
        }
        drop(target.open().unwrap());

        let set = "SELECT require_approval_set FROM project_registry WHERE identity =";
        assert_eq!(target.int(&format!("{set} 'off'")), 1, "{dialect}");
        assert_eq!(target.int(&format!("{set} 'on'")), 0, "{dialect}");
    }
}

/// #1729 (research R10): upgrading a version 2 database gives every existing enrollment, pending
/// ones included, its own non-null `token_id`, and leaves the rest of the row as it was.
#[test]
fn the_enrollment_ca_migration_backfills_distinct_token_ids_for_pending_enrollments() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("orchestrator");
    for dialect in ["sqlite", "postgres"] {
        let target = match dialect {
            "sqlite" => Target::sqlite(),
            _ => match Target::postgres() {
                Some(target) => target,
                None => continue,
            },
        };
        target
            .run_migrations(migration_dir(dialect, 2, &[]).path())
            .unwrap();
        target.execute(&std::fs::read_to_string(fixtures.join(dialect).join("v0002.sql")).unwrap());
        target.execute(
            "INSERT INTO enrollments VALUES ('default','p1','u1',120,9999999990,NULL,NULL);\
             INSERT INTO enrollments VALUES ('default','p2','u1',121,9999999991,NULL,NULL);",
        );
        drop(target.open().unwrap());
        assert_eq!(
            target.int("SELECT count(*) FROM enrollments"),
            3,
            "{dialect}"
        );
        assert_eq!(
            target
                .int("SELECT count(DISTINCT token_id) FROM enrollments WHERE token_id IS NOT NULL"),
            3,
            "{dialect}: distinct, non-null"
        );
        assert_eq!(
            target.int(
                "SELECT count(*) FROM enrollments WHERE token_hash IN ('p1','p2') \
                 AND redeemed_at IS NULL AND revoked_at IS NULL AND expires_at > 9999999000"
            ),
            2,
            "{dialect}: pending rows keep their state"
        );
    }
}

/// #2126 M4 (T029): a database at schema 3 holding an M1 mapping in `project_tokens` upgrades with
/// a registry entry for the mapped project, its mapping intact.
#[test]
fn the_m1_mapping_moves_into_the_registry_without_loss() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("orchestrator");
    let target = Target::sqlite();
    target
        .run_migrations(migration_dir("sqlite", 3, &[]).path())
        .unwrap();
    target.execute(&std::fs::read_to_string(fixtures.join("sqlite").join("v0003.sql")).unwrap());
    drop(target.open().unwrap());
    assert_eq!(
        target.int(
            "SELECT count(*) FROM project_registry r JOIN project_tokens m \
             ON m.tenant_id = r.tenant_id AND m.project_identity = r.identity \
             WHERE r.identity = 'remote:github.com/acme-org/app' \
             AND m.token_id = '8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f'"
        ),
        1
    );
}

/// #2341 (T001, research R6): upgrading a version 14 database adds `project_registry.issue_tracker`,
/// NULL ("not set yet") on every existing project, and an empty `tracker_reports` table keyed by
/// tenant, daemon and project, in both dialects.
#[test]
fn the_issue_tracker_migration_adds_a_null_column_and_the_tracker_reports_table() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("orchestrator");
    for dialect in ["sqlite", "postgres"] {
        let target = match dialect {
            "sqlite" => Target::sqlite(),
            _ => match Target::postgres() {
                Some(target) => target,
                None => continue,
            },
        };
        target
            .run_migrations(migration_dir(dialect, 14, &[]).path())
            .unwrap();
        target.execute(&std::fs::read_to_string(fixtures.join(dialect).join("v0014.sql")).unwrap());
        drop(target.open().unwrap());
        assert_eq!(
            target.int("SELECT count(*) FROM project_registry WHERE issue_tracker IS NULL"),
            1,
            "{dialect}: the existing project's tracker is not set yet"
        );
        assert_eq!(
            target.int("SELECT count(*) FROM tracker_reports"),
            0,
            "{dialect}"
        );
        let (on, off) = match dialect {
            "sqlite" => ("1", "0"),
            _ => ("true", "false"),
        };
        target.execute(&format!(
            "INSERT INTO tracker_reports (tenant_id, daemon_id, project_id, github_issues_on, \
             jira_on) VALUES ('default','d1','remote:github.com/acme-org/tool',{on},{off})"
        ));
        assert_eq!(
            target.int("SELECT count(*) FROM tracker_reports WHERE daemon_id = 'd1'"),
            1,
            "{dialect}"
        );
    }
}

/// #2451 (T005, FR-008, FR-009): upgrading a version 17 database that holds M5's `implicit`
/// coordinator and a unit leaves one record named `implicit`, no creator, an empty selection and
/// the unit's row; the name is unique per tenant. Both dialects.
#[test]
fn the_coordinators_migration_names_the_implicit_row_and_adds_an_empty_selection_table() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("orchestrator");
    for dialect in ["sqlite", "postgres"] {
        let target = match dialect {
            "sqlite" => Target::sqlite(),
            _ => match Target::postgres() {
                Some(target) => target,
                None => continue,
            },
        };
        target
            .run_migrations(migration_dir(dialect, 17, &[]).path())
            .unwrap();
        target.execute(&std::fs::read_to_string(fixtures.join(dialect).join("v0017.sql")).unwrap());
        drop(target.open().unwrap());
        assert_eq!(
            target.int(
                "SELECT count(*) FROM coordinators WHERE id = 'implicit' AND name = 'implicit' \
                 AND creator IS NULL AND created_at = 0"
            ),
            1,
            "{dialect}: the implicit record is named implicit with no creator"
        );
        assert_eq!(
            target.int("SELECT count(*) FROM coordinators"),
            1,
            "{dialect}"
        );
        assert_eq!(
            target.int("SELECT count(*) FROM coordinator_projects"),
            0,
            "{dialect}: an empty selection"
        );
        assert_eq!(
            target.int("SELECT count(*) FROM units"),
            1,
            "{dialect}: the unit stays"
        );
        assert_eq!(
            target.int("SELECT max(version) FROM _sqlx_migrations"),
            newest_shipped(dialect),
            "{dialect}"
        );
    }
}

/// #2814 (T005, FR-003, SC-010): a version 25 store with a task in every state is placed on the
/// board: nothing is stopped or dropped, a phase may start over its limit, every item holds a slot,
/// and `facts_at` is 0, so a stored result moves nothing before GitHub is read again. Both dialects.
#[test]
fn the_kanban_migration_places_every_task_on_the_board() {
    let project = "remote:github.com/acme-org/tool";
    let monitor = |id: &str, number: u32, state: &str, ended: &str, unit: &str| {
        format!(
            "INSERT INTO pr_monitors (tenant_id, id, coordinator_id, project, repository, number, \
             state, ci, review, ended_at, created_at) VALUES \
             ('default','{id}','c1','{project}','tool',{number},'{state}','passing','none',{ended},100); \
             INSERT INTO pr_monitor_units VALUES ('default','{id}','{unit}',1);"
        )
    };
    let task = |id: &str, state: &str, cause: &str, unit: &str, updated: i64| {
        format!(
            "INSERT INTO queue_tasks VALUES ('default','{id}','c1','{project}','T','B',0,NULL,\
             '{state}',{cause},7,{unit},100,{updated},NULL);"
        )
    };
    for dialect in ["sqlite", "postgres"] {
        let target = match dialect {
            "sqlite" => Target::sqlite(),
            _ => match Target::postgres() {
                Some(target) => target,
                None => continue,
            },
        };
        target
            .run_migrations(migration_dir(dialect, 25, &[]).path())
            .unwrap();
        let mut seed = [
            task("queued", "queued", "NULL", "NULL", 201),
            task("blocked", "blocked", "'project_removed'", "NULL", 202),
            task("open-pr", "running", "NULL", "'u-open'", 203),
            task("merged-pr", "running", "NULL", "'u-merged'", 204),
            task("starting", "running", "NULL", "NULL", 205),
            task("done", "done", "NULL", "'u-done'", 206),
            task("failed", "failed", "NULL", "'u-failed'", 207),
            task("cancelled", "cancelled", "NULL", "NULL", 208),
            monitor("m1", 1, "open", "NULL", "u-open"),
            // The same unit's second pull request is merged: one open one is enough for CI.
            monitor("m2", 2, "merged", "NULL", "u-open"),
            monitor("m3", 3, "merged", "150", "u-merged"),
            // An ended task keeps its ending although its pull request is still open.
            monitor("m4", 4, "open", "NULL", "u-done"),
        ]
        .concat();
        // IMPLEMENT starts over its default limit of 2 (FR-003).
        for n in 0..3 {
            seed.push_str(&task(&format!("work-{n}"), "running", "NULL", "'u-w'", 209));
        }
        target.execute(&seed);
        drop(target.open().unwrap());

        for (id, phase, since) in [
            ("queued", "todo", 201),
            ("blocked", "todo", 202),
            ("open-pr", "ci", 203),
            ("merged-pr", "implement", 204),
            ("starting", "implement", 205),
            ("done", "done", 206),
            ("failed", "failed", 207),
            ("cancelled", "cancelled", 208),
            ("work-0", "implement", 209),
            ("work-1", "implement", 209),
            ("work-2", "implement", 209),
        ] {
            assert_eq!(
                target.int(&format!(
                    "SELECT count(*) FROM queue_tasks WHERE id = '{id}' AND phase = '{phase}' \
                     AND phase_since = {since} AND holds_slot = 1 AND fast_path = 0 \
                     AND want IS NULL AND version = 7"
                )),
                1,
                "{dialect}: {id} is in {phase} since {since}"
            );
        }
        for (what, sql, want) in [
            (
                "only the item in CI has a report, in milliseconds",
                "SELECT sum(reported_at) FROM queue_tasks WHERE reported_at IS NOT NULL",
                203_000,
            ),
            (
                "the blocked task keeps its cause",
                "SELECT count(*) FROM task_blocks WHERE task_id = 'blocked' \
                 AND cause = 'project_removed' AND since = 202",
                1,
            ),
            (
                "no other task is blocked",
                "SELECT count(*) FROM task_blocks",
                1,
            ),
            (
                "no result counts before GitHub is read again",
                "SELECT count(*) FROM pr_monitors WHERE facts_at = 0",
                4,
            ),
            (
                "nothing is recorded as a move",
                "SELECT count(*) FROM board_moves",
                0,
            ),
            ("no plan yet", "SELECT count(*) FROM task_plans", 0),
            (
                "every project uses the defaults",
                "SELECT count(*) FROM project_registry WHERE kanban IS NOT NULL",
                0,
            ),
        ] {
            assert_eq!(
                target.int(&format!("SELECT CAST(({sql}) AS BIGINT)")),
                want,
                "{dialect}: {what}"
            );
        }
    }
}

/// #2915 T001: a task that was there before the migration was neither told nor started, and the
/// rows of the worker pods start with nothing failed, briefed or silenced.
#[test]
fn the_worker_pods_migration_adds_empty_tables_and_leaves_every_task_untold() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_worker_pods.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        target.execute(
            "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
             position, state, version, created_at, updated_at) \
             VALUES ('default','t1','c1','p','T','B',0,'queued',1,100,100)",
        );
        drop(target.open().unwrap());
        for table in ["worker_pods", "room_backoff"] {
            assert_eq!(target.int(&format!("SELECT count(*) FROM {table}")), 0);
        }
        target.execute(
            "INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, \
             start_id, state, created_at, updated_at) \
             VALUES ('default','u1','c1','p','b','w','s1','starting',100,100); \
             INSERT INTO room_backoff (tenant_id) VALUES ('default');",
        );
        for (what, sql) in [
            (
                "the task was not told and has no last start",
                "SELECT count(*) FROM queue_tasks WHERE id = 't1' AND told_at IS NULL \
                 AND last_start IS NULL AND start_cause IS NULL",
            ),
            (
                "a new row has no attempt, no brief and no instance",
                "SELECT count(*) FROM worker_pods WHERE attempts = 0 AND briefed = 0 \
                 AND instance IS NULL AND step IS NULL AND over IS NULL AND confirmed_by IS NULL \
                 AND task_id IS NULL AND cause IS NULL AND cause_detail IS NULL \
                 AND online_at IS NULL AND running_since IS NULL AND unlinked_since IS NULL \
                 AND over_at IS NULL AND unsaved IS NULL AND checked_at IS NULL",
            ),
            (
                "nothing is silenced",
                "SELECT count(*) FROM room_backoff WHERE step = 0 AND quiet_until IS NULL",
            ),
        ] {
            assert_eq!(target.int(sql), 1, "{dialect}: {what}");
        }
    }
}

/// #2956: a task of before the migration was never on hold and has no mark, and a worker's pod that
/// ran has its node.
#[test]
fn the_hold_migration_leaves_every_task_as_never_held_and_gives_running_pods_their_node() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_hold_and_first.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        target.execute(
            "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
             position, state, version, created_at, updated_at, phase, phase_since, holds_slot) \
             VALUES ('default','t1','c1','p','T','B',0,'running',1,100,100,'ci',100,0); \
             INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, \
             start_id, state, running_since, created_at, updated_at) VALUES \
             ('default','ran','c1','p','b','w','s1','running',90,80,90), \
             ('default','starts','c1','p','b','w','s2','starting',NULL,80,90);",
        );
        drop(target.open().unwrap());
        for (what, sql) in [
            (
                "never held, no mark, no order",
                "SELECT count(*) FROM queue_tasks WHERE id = 't1' AND holds_slot = 0 \
                 AND on_hold_at IS NULL AND on_hold_by IS NULL AND on_hold_for IS NULL \
                 AND resumed_at IS NULL AND hold_note IS NULL AND first_order IS NULL \
                 AND first_by IS NULL AND first_at IS NULL AND orders = 0",
            ),
            (
                "only the pod that ran has a node",
                "SELECT count(*) FROM worker_pods WHERE on_node = 1 AND unit_id = 'ran'",
            ),
            (
                "the other has none",
                "SELECT count(*) FROM worker_pods WHERE on_node = 0 AND unit_id = 'starts'",
            ),
        ] {
            assert_eq!(target.int(sql), 1, "{dialect}: {what}");
        }
    }
}

/// #2904 R10: a worker that was dead before the migration is dead since the earliest of the marks
/// that say so, and no task is released by it.
#[test]
fn the_dead_since_migration_reads_the_earliest_mark_of_a_dead_worker() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_dead_since.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        for task in ["failed", "stopped", "lost", "away", "two", "asks", "free"] {
            target.execute(&format!(
                "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
                 position, state, version, created_at, updated_at, phase, phase_since, holds_slot) \
                 VALUES ('default','{task}','c1','p','T','B',0,'running',1,100,100,'ci',100,1)"
            ));
        }
        for (task, cause, since) in [
            ("failed", "worker_failed", 201),
            ("stopped", "worker_stopped", 202),
            ("lost", "workspace_lost", 203),
            ("away", "unreachable", 204),
            ("two", "question", 150),
            ("two", "unreachable", 300),
            ("two", "worker_stopped", 250),
            ("asks", "question", 160),
        ] {
            target.execute(&format!(
                "INSERT INTO task_blocks (tenant_id, task_id, cause, detail, since) \
                 VALUES ('default','{task}','{cause}',NULL,{since})"
            ));
        }
        drop(target.open().unwrap());
        for (task, since) in [
            ("failed", "= 201"),
            ("stopped", "= 202"),
            ("lost", "= 203"),
            ("away", "= 204"),
            ("two", "= 250"),
            ("asks", "IS NULL"),
            ("free", "IS NULL"),
        ] {
            let sql = format!(
                "SELECT count(*) FROM queue_tasks WHERE id = '{task}' AND dead_since {since} \
                 AND slot_released = 0 AND holds_slot = 1"
            );
            assert_eq!(target.int(&sql), 1, "{dialect}: {task}");
        }
    }
}

/// #3230 T004: a message of before the migration was neither listed nor withdrawn, and no offer of
/// room is known.
#[test]
fn the_wake_classes_migration_leaves_every_message_unlisted_and_no_offer_known() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_wake_classes.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        target.execute(
            "INSERT INTO message_state (tenant_id, message_id, pointer_pending) \
             VALUES ('default','m1',1)",
        );
        drop(target.open().unwrap());
        let kept = "SELECT count(*) FROM message_state WHERE message_id = 'm1' \
             AND pointer_pending = 1 AND listed_at IS NULL AND withdrawn_at IS NULL";
        assert_eq!(target.int(kept), 1, "{dialect}");
        assert_eq!(
            target.int("SELECT count(*) FROM capacity_offers"),
            0,
            "{dialect}"
        );
        // One row for each task of an offer.
        target.execute(
            "INSERT INTO capacity_offers (tenant_id, message_id, task_id, coordinator_id, phase, \
             held) VALUES ('default','m1','t1','c1','plan',1), ('default','m1','t2','c1','plan',1)",
        );
        assert_eq!(
            target.int("SELECT count(*) FROM capacity_offers WHERE held = 1"),
            2,
            "{dialect}"
        );
    }
}

/// #2968 T002: a worker of before has its pod, and nobody knows what it was given.
#[test]
fn the_worker_places_migration_leaves_every_pod_where_it_is() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_worker_places.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        target.execute(
            "INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, \
             start_id, state, created_at, updated_at) \
             VALUES ('default','u1','c1','p','b','w','s1','kept',100,100)",
        );
        drop(target.open().unwrap());
        let kept = "SELECT count(*) FROM worker_pods WHERE pod = 'present' AND by_hand = 0 \
             AND away_since IS NULL AND active_at IS NULL AND wanted_since IS NULL \
             AND received IS NULL";
        assert_eq!(target.int(kept), 1, "{dialect}");
    }
}

/// #2996 T024: the tables of the workers' values start empty, and what one row per setting or per
/// repeat rests on is refused by the store itself.
#[test]
fn the_worker_tuning_migration_adds_its_tables_and_keeps_one_row_where_one_may_be() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_worker_tuning.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        target.execute(
            "INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, \
             start_id, state, created_at, updated_at) \
             VALUES ('default','u1','c1','p','b','w','s1','running',100,100)",
        );
        drop(target.open().unwrap());
        for table in [
            "worker_evidence",
            "worker_proposals",
            "worker_changes",
            "worker_settings_writes",
        ] {
            assert_eq!(target.int(&format!("SELECT count(*) FROM {table}")), 0);
        }
        let kept = "SELECT count(*) FROM worker_pods WHERE resize = 'none' AND failure IS NULL \
             AND resize_memory IS NULL AND resize_cpu IS NULL AND memory_peak IS NULL \
             AND memory_peak_at IS NULL AND measurements IS NULL";
        assert_eq!(target.int(kept), 1, "{dialect}: a worker of before");
        let asked = "SELECT count(*) FROM coordinators WHERE last_user_prompt_at IS NOT NULL";
        assert_eq!(target.int(asked), 0, "{dialect}");

        let takes = |sql: &str| {
            let sql = sql.to_owned();
            target.with_pool(|pool| async move { sqlx::raw_sql(&sql).execute(&pool).await.is_ok() })
        };
        let proposal = |id: &str, setting: &str, state: &str| {
            takes(&format!(
                "INSERT INTO worker_proposals (tenant_id, id, project, setting, new_value, reason, \
                 evidence, coordinator, state, created_at) \
                 VALUES ('default','{id}','p','{setting}','8Gi','r','[]','c1','{state}',100)"
            ))
        };
        assert!(proposal("1", "memory", "declined") && proposal("2", "memory", "replaced"));
        assert!(proposal("3", "memory", "open") && proposal("4", "cpu", "applying"));
        assert!(
            !proposal("5", "memory", "applying"),
            "{dialect}: one is open"
        );
        assert!(!proposal("6", "cpu", "open"), "{dialect}: one is applied");
        let write = |setting: &str, change: &str| {
            takes(&format!(
                "INSERT INTO worker_settings_writes (tenant_id, project, setting, change_id, \
                 by_user, at) VALUES ('default','p','{setting}','{change}','jo',100)"
            ))
        };
        assert!(write("memory", "a") && write("cpu", "b"));
        assert!(!write("memory", "c"), "{dialect}: one write at a time");
        let evidence = |id: &str, kind: &str, value: &str| {
            takes(&format!(
                "INSERT INTO worker_evidence (tenant_id, id, project, coordinator, unit, kind, \
                 measured, value_in_force, first_at, last_at, last_source) \
                 VALUES ('default','{id}','p','c1','u1','{kind}','m','{value}',100,100,'s')"
            ))
        };
        assert!(evidence("1", "out_of_memory", "4Gi") && evidence("2", "out_of_memory", "8Gi"));
        assert!(evidence("3", "memory_use", "4Gi"));
        assert!(
            !evidence("4", "out_of_memory", "4Gi"),
            "{dialect}: a repeat"
        );
        let changed =
            "INSERT INTO worker_changes (tenant_id, id, project, setting, by_user, reason, \
             at) VALUES ('default','1','p','memory','jo','r',100)";
        assert!(
            takes(changed),
            "{dialect}: a change to no value from no value"
        );
    }
}

/// #2996 T086: a worker of before the migration reported nothing, and one failure of a script and one
/// report of a setting are kept.
/// #3141 T036: the tables of token use, their keys and indexes, and the time of a move in
/// milliseconds, which a move of before does not have.
#[test]
fn the_token_use_migration_adds_its_tables_and_leaves_old_moves_without_milliseconds() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_token_use.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        target.execute(
            "INSERT INTO board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at) \
             VALUES ('default',1,'t1','todo','plan','started',100)",
        );
        drop(target.open().unwrap());
        let old = "SELECT count(*) FROM board_moves WHERE at_ms IS NULL";
        assert_eq!(target.int(old), 1, "{dialect}: an old move");

        let takes = |sql: &'static str| {
            target.with_pool(|pool| async move { sqlx::raw_sql(sql).execute(&pool).await.is_ok() })
        };
        for row in [
            "INSERT INTO token_use_sessions (tenant_id, session_id, daemon_id, first_at, last_at) \
             VALUES ('default','s','d',1,2)",
            "INSERT INTO token_use_days (tenant_id, session_id, day, body) \
             VALUES ('default','s',20000,'{}')",
            "INSERT INTO token_use_requests (tenant_id, request_id, session_id) \
             VALUES ('default','msg_1','s')",
            "INSERT INTO token_use_marks (tenant_id, subject, subject_id, rule, key, state, \
             set_by, set_at) VALUES ('default','project','p','r','k','done','u',1)",
        ] {
            assert!(
                takes(row) && !takes(row),
                "{dialect}: one row of a key: {row}"
            );
        }
        let defaults = "SELECT count(*) FROM token_use_sessions WHERE terminal = 0 \
             AND at_least = 0 AND project IS NULL AND incomplete IS NULL";
        assert_eq!(target.int(defaults), 1, "{dialect}");
        let indexes = match dialect {
            "sqlite" => {
                "SELECT count(*) FROM sqlite_master WHERE type = 'index' \
                 AND name LIKE 'token_use_by_%'"
            }
            _ => {
                "SELECT count(*) FROM pg_indexes WHERE schemaname = current_schema() \
                 AND indexname LIKE 'token_use_by_%'"
            }
        };
        assert_eq!(target.int(indexes), 4, "{dialect}");
    }
}

#[test]
fn the_worker_script_migration_adds_its_tables_and_keeps_one_row_where_one_may_be() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_worker_script.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        target.execute(
            "INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, \
             start_id, state, created_at, updated_at) \
             VALUES ('default','u1','c1','p','b','w','s1','running',100,100)",
        );
        drop(target.open().unwrap());
        let kept = "SELECT count(*) FROM worker_pods WHERE script_result IS NULL \
             AND not_in_effect IS NULL";
        assert_eq!(target.int(kept), 1, "{dialect}: a worker of before");
        let takes = |sql: &'static str| {
            target.with_pool(|pool| async move { sqlx::raw_sql(sql).execute(&pool).await.is_ok() })
        };
        let told = "INSERT INTO worker_script_told VALUES ('default','p','c1','h',100)";
        assert!(takes(told) && !takes(told), "{dialect}: told once");
        let report = "INSERT INTO worker_setting_reports (tenant_id, project, setting, unit, \
             value_hash, reported_at) VALUES ('default','p','env:A','u1','v',100)";
        assert!(takes(report) && !takes(report), "{dialect}: the newest");
    }
}

/// #3060 T038: a task, its worker and its card of before the migration have no flow, and a task has one
/// flow and one hand-off.
#[test]
fn the_task_flows_migration_adds_its_tables_and_leaves_what_runs_without_a_flow() {
    for target in targets() {
        let dialect = target.dialect();
        let before = migration_names(dialect)
            .iter()
            .position(|name| name.ends_with("_task_flows.sql"))
            .expect("the migration is shipped");
        target
            .run_migrations(migration_dir(dialect, before, &[]).path())
            .unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/orchestrator")
            .join(dialect)
            .join("v0046.sql");
        target.execute(&std::fs::read_to_string(fixture).unwrap());
        drop(target.open().unwrap());
        for kept in [
            "SELECT count(*) FROM queue_tasks WHERE flow_refusal IS NULL",
            "SELECT count(*) FROM units WHERE person_since IS NULL",
        ] {
            assert!(target.int(kept) > 0, "{dialect}: {kept}");
        }
        assert_eq!(target.int("SELECT count(*) FROM task_flows"), 0);
        let takes = |sql: &'static str| {
            target.with_pool(|pool| async move { sqlx::raw_sql(sql).execute(&pool).await.is_ok() })
        };
        let flow = "INSERT INTO task_flows VALUES ('default','t',1,'app','c',1,'0.18.0','d','{}','{}',100)";
        assert!(takes(flow) && !takes(flow), "{dialect}: one for a task");
        let due = "INSERT INTO task_hand_offs (tenant_id, task_id, state, due_since) \
             VALUES ('default','t','due',100)";
        assert!(takes(due) && !takes(due), "{dialect}: one for a task");
        let fresh = "SELECT count(*) FROM task_hand_offs WHERE tries = 0 AND told = 0 \
             AND prompted_at IS NULL";
        assert_eq!(target.int(fresh), 1, "{dialect}");
    }
}

/// #3440: the pool these tests seed and read a temporary database through waits for no disk.
#[test]
fn the_tests_own_sqlite_pool_syncs_nothing() {
    assert_eq!(Target::sqlite().int("PRAGMA synchronous"), 0);
}
