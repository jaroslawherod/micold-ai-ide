//! What a registry save writes (#3511): only the rows that changed, however many are stored.

use std::sync::Arc;

use micold_core::fleet::record::{DaemonRecord, Health, OwnerId};
use micold_core::fleet::store::RegistryStore as _;
use micold_orchestrator::fleet::registry_store::SqlRegistryStore;
use micold_orchestrator::platform::store::StoreHandle;

use crate::store_suite::daemon;
use crate::store_support::{dialect_handles, text_rows};

/// Note every insert and update of a `daemons` row in `row_writes`.
fn count_row_writes(handle: &StoreHandle, dialect: &str) {
    let sql = if dialect == "postgres" {
        "CREATE TABLE row_writes (id TEXT NOT NULL); \
         CREATE FUNCTION note_row_write() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN INSERT INTO row_writes VALUES (NEW.id); RETURN NEW; END $$; \
         CREATE TRIGGER daemons_written AFTER INSERT OR UPDATE ON daemons \
         FOR EACH ROW EXECUTE FUNCTION note_row_write();"
    } else {
        "CREATE TABLE row_writes (id TEXT NOT NULL); \
         CREATE TRIGGER daemons_inserted AFTER INSERT ON daemons \
         BEGIN INSERT INTO row_writes VALUES (NEW.id); END; \
         CREATE TRIGGER daemons_updated AFTER UPDATE ON daemons \
         BEGIN INSERT INTO row_writes VALUES (NEW.id); END;"
    };
    handle
        .block_on(async { sqlx::raw_sql(sql).execute(handle.pool()).await })
        .unwrap()
        .unwrap();
}

/// Save `records` and say which rows that wrote.
fn written(
    store: &SqlRegistryStore,
    handle: &StoreHandle,
    records: &[DaemonRecord],
) -> Vec<String> {
    let clear = "DELETE FROM row_writes";
    handle
        .block_on(async { sqlx::query(clear).execute(handle.pool()).await })
        .unwrap()
        .unwrap();
    store.save(records).unwrap();
    let rows = text_rows(handle, "SELECT id FROM row_writes ORDER BY id");
    rows.into_iter().flatten().collect()
}

#[test]
fn a_save_writes_only_the_rows_that_changed() {
    for (dialect, handle, _keep) in dialect_handles() {
        let store = SqlRegistryStore::new(Arc::clone(&handle));
        let mut records: Vec<DaemonRecord> = (0..4)
            .map(|n| daemon("default", &format!("linked-{n}"), "up"))
            .collect();
        records.extend((0..178).map(|n| {
            let mut record = daemon("default", &format!("offline-{n:03}"), "down");
            record.health = Health::Offline;
            record
        }));
        records[4].owner = OwnerId::parse("ann");
        store.save(&records).unwrap();
        count_row_writes(&handle, dialect);

        let none: Vec<String> = Vec::new();
        assert_eq!(
            written(&store, &handle, &records),
            none,
            "{dialect}: as stored"
        );
        // An `unowned` record keeps the stored owner, so it changes nothing.
        records[4].owner = OwnerId::Unowned;
        assert_eq!(
            written(&store, &handle, &records),
            none,
            "{dialect}: unowned"
        );

        records[0].last_seen += 1;
        assert_eq!(
            written(&store, &handle, &records),
            ["linked-0"],
            "{dialect}: a keepalive"
        );

        records[1].health = Health::Offline;
        records[5].owner = OwnerId::parse("bob");
        records.remove(6);
        records.push(daemon("default", "new", "added"));
        assert_eq!(
            written(&store, &handle, &records),
            ["linked-1", "new", "offline-001"],
            "{dialect}: health, owner, new"
        );

        records[4].owner = OwnerId::parse("ann");
        records.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
        assert_eq!(store.load().unwrap(), records, "{dialect}: all persisted");
    }
}
