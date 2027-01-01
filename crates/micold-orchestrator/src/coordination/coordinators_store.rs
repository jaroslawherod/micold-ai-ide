//! The orchestrator's coordinator rows and project selections over the SQL store (#2451,
//! migration 0018). The selection has no foreign key to the project registry: a project removed
//! from it keeps its id in every selection (spec edge case). The input limits are enforced here,
//! not only by the caller (FR-010).

use crate::platform::store::Reading;
use std::collections::HashMap;
use std::convert::Infallible;
use std::future::Future;
use std::sync::Arc;

use micold_core::coordination::coordinator::{
    unix_now, validate_set, ChoicesChange, CoordinatorChoices, CoordinatorError, CoordinatorRecord,
    NewCoordinator, ProjectChange, SessionPicks,
};
use micold_core::coordination::settings::{Approval, CoordinatorSettings};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::CoordinatorStore;
use sqlx::any::AnyRow;
use sqlx::Row as _;

use crate::coordination::board_store::lock_board_in;
use crate::coordination::settings_store::coordinator_rows_in;
use crate::platform::store::StoreHandle;

/// The coordinators of one tenant.
pub struct SqlCoordinatorStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlCoordinatorStore {
    /// The coordinators of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// A driver error: the name index's violation is [`CoordinatorError::DuplicateName`], read
    /// before `map_error` folds every constraint into one `Refused`.
    fn error(&self, error: &sqlx::Error) -> CoordinatorError {
        match error {
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                CoordinatorError::DuplicateName
            }
            other => CoordinatorError::Store(self.db.map_error(other)),
        }
    }

    fn run<T>(
        &self,
        work: impl Future<Output = Result<T, sqlx::Error>>,
    ) -> Result<T, CoordinatorError> {
        self.db.block_on(work)?.map_err(|error| self.error(&error))
    }

    fn record(row: &AnyRow, projects: Vec<String>) -> Result<CoordinatorRecord, sqlx::Error> {
        Ok(CoordinatorRecord {
            id: CoordinatorId::new(row.try_get::<String, _>("id")?),
            name: row.try_get("name")?,
            creator: row.try_get("creator")?,
            created_at: row.try_get("created_at")?,
            projects,
            choices: Self::choices(row)?,
            auto_fix: row.try_get::<i64, _>("auto_fix")? != 0,
        })
    }

    /// The four values of `row`; one that is no name any more reads as `Default` (#2811 FR-003a).
    fn choices(row: &AnyRow) -> Result<CoordinatorChoices, sqlx::Error> {
        Ok(CoordinatorChoices {
            own: SessionPicks::stored(row.try_get("model")?, row.try_get("effort")?),
            workers: SessionPicks::stored(
                row.try_get("worker_model")?,
                row.try_get("worker_effort")?,
            ),
        })
    }

    /// [`CoordinatorStore::set_projects`] that writes only when `allow` accepts the coordinator's
    /// stored approval and selection, both read in the writing transaction (#3247, research R7).
    pub(super) fn set_projects_if<E>(
        &self,
        id: &CoordinatorId,
        projects: Vec<String>,
        allow: impl FnOnce(Option<Approval>, &[String]) -> Result<(), E>,
    ) -> Result<Result<ProjectChange, E>, CoordinatorError> {
        let after = validate_set(id, projects)?;
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            // First, as every change of the board's values: the approval does not move meanwhile.
            lock_board_in(&mut tx, &self.tenant()).await?;
            // The row lock: on PostgreSQL `begin_write` locks no row, so two sets of one
            // coordinator would both read the same old list; this statement queues them.
            let locked =
                sqlx::query("UPDATE coordinators SET name = name WHERE tenant_id = $1 AND id = $2")
                    .bind(self.tenant())
                    .bind(id.as_str().to_owned())
                    .execute(&mut *tx)
                    .await?;
            if locked.rows_affected() == 0 {
                return Ok(Err(CoordinatorError::NotFound));
            }
            let name: String = sqlx::query_scalar(
                "SELECT name FROM coordinators WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .fetch_one(&mut *tx)
            .await?;
            let before: Vec<String> = sqlx::query_scalar(
                "SELECT project FROM coordinator_projects \
                 WHERE tenant_id = $1 AND coordinator_id = $2 ORDER BY project",
            )
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .fetch_all(&mut *tx)
            .await?;
            let mut rows =
                coordinator_rows_in(&mut Reading::fresh(&self.db, &mut tx), &self.tenant()).await?;
            let own = rows.remove(id.as_str()).unwrap_or_default();
            let own = own.iter().map(|(s, v)| (s.as_str(), v.as_str()));
            let approval = CoordinatorSettings::read(own, true).0.approval;
            if let Err(refused) = allow(approval, &before) {
                return Ok(Ok(Err(refused)));
            }
            sqlx::query(
                "DELETE FROM coordinator_projects WHERE tenant_id = $1 AND coordinator_id = $2",
            )
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            for project in &after {
                sqlx::query(
                    "INSERT INTO coordinator_projects (tenant_id, coordinator_id, project) \
                     VALUES ($1, $2, $3)",
                )
                .bind(self.tenant())
                .bind(id.as_str().to_owned())
                .bind(project.clone())
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            Ok(Ok(Ok(ProjectChange {
                name,
                before,
                after: after.clone(),
            })))
        })?
    }
}

const COLUMNS: &str = "id, name, creator, created_at, model, effort, worker_model, worker_effort, \
     auto_fix";

impl CoordinatorStore for SqlCoordinatorStore {
    fn create(
        &self,
        new: NewCoordinator,
        creator: &str,
    ) -> Result<CoordinatorRecord, CoordinatorError> {
        let id = uuid::Uuid::new_v4().to_string();
        let created_at = unix_now();
        let (model, effort) = new.choices().own.to_stored();
        let (worker_model, worker_effort) = new.choices().workers.to_stored();
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "INSERT INTO coordinators (tenant_id, id, name, creator, created_at, model, \
                 effort, worker_model, worker_effort) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(self.tenant())
            .bind(id.clone())
            .bind(new.name().to_owned())
            .bind(creator.to_owned())
            .bind(created_at)
            .bind(model)
            .bind(effort)
            .bind(worker_model)
            .bind(worker_effort)
            .execute(&mut *tx)
            .await?;
            for project in new.projects() {
                sqlx::query(
                    "INSERT INTO coordinator_projects (tenant_id, coordinator_id, project) \
                     VALUES ($1, $2, $3)",
                )
                .bind(self.tenant())
                .bind(id.clone())
                .bind(project.clone())
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await
        })?;
        Ok(CoordinatorRecord {
            id: CoordinatorId::new(id),
            name: new.name().to_owned(),
            creator: Some(creator.to_owned()),
            created_at,
            projects: new.projects().to_vec(),
            choices: new.choices().clone(),
            // The column's default.
            auto_fix: true,
        })
    }

    fn set_projects(
        &self,
        id: &CoordinatorId,
        projects: Vec<String>,
    ) -> Result<ProjectChange, CoordinatorError> {
        let allow = |_: Option<Approval>, _: &[String]| Ok::<(), Infallible>(());
        match self.set_projects_if(id, projects, allow)? {
            Ok(change) => Ok(change),
            Err(never) => match never {},
        }
    }

    fn set_choices(
        &self,
        id: &CoordinatorId,
        choices: CoordinatorChoices,
    ) -> Result<ChoicesChange, CoordinatorError> {
        let (model, effort) = choices.own.to_stored();
        let (worker_model, worker_effort) = choices.workers.to_stored();
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            // The row lock, as in `set_projects`: the values before are those this write replaces.
            sqlx::query("UPDATE coordinators SET name = name WHERE tenant_id = $1 AND id = $2")
                .bind(self.tenant())
                .bind(id.as_str().to_owned())
                .execute(&mut *tx)
                .await?;
            let row = sqlx::query(&format!(
                "SELECT {COLUMNS} FROM coordinators WHERE tenant_id = $1 AND id = $2"
            ))
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .fetch_optional(&mut *tx)
            .await?;
            let Some(row) = row else {
                return Ok(Err(CoordinatorError::NotFound));
            };
            sqlx::query(
                "UPDATE coordinators SET model = $3, effort = $4, worker_model = $5, \
                 worker_effort = $6 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .bind(model)
            .bind(effort)
            .bind(worker_model)
            .bind(worker_effort)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Ok(ChoicesChange {
                name: row.try_get("name")?,
                before: Self::choices(&row)?,
                after: choices.clone(),
            }))
        })?
    }

    fn get(&self, id: &CoordinatorId) -> Result<Option<CoordinatorRecord>, CoordinatorError> {
        self.run(async {
            let row = sqlx::query(&format!(
                "SELECT {COLUMNS} FROM coordinators WHERE tenant_id = $1 AND id = $2"
            ))
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            let Some(row) = row else { return Ok(None) };
            let projects = sqlx::query_scalar(
                "SELECT project FROM coordinator_projects \
                 WHERE tenant_id = $1 AND coordinator_id = $2 ORDER BY project",
            )
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .fetch_all(self.db.pool())
            .await?;
            Self::record(&row, projects).map(Some)
        })
    }

    fn list(&self) -> Result<Vec<CoordinatorRecord>, CoordinatorError> {
        self.run(async {
            let tenant = self.tenant();
            let sql = format!(
                "SELECT {COLUMNS} FROM coordinators WHERE tenant_id = $1 ORDER BY created_at, id"
            );
            let rows = self.db.select_cached(&sql, &[&tenant]).await?;
            let sql = "SELECT coordinator_id, project FROM coordinator_projects \
                 WHERE tenant_id = $1 ORDER BY coordinator_id, project";
            let selected: Vec<(String, String)> = self
                .db
                .select_cached(sql, &[&tenant])
                .await?
                .iter()
                .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
                .collect::<Result<_, sqlx::Error>>()?;
            let mut by_coordinator: HashMap<String, Vec<String>> = HashMap::new();
            for (coordinator, project) in selected {
                by_coordinator.entry(coordinator).or_default().push(project);
            }
            rows.iter()
                .map(|row| {
                    let id: String = row.try_get("id")?;
                    Self::record(row, by_coordinator.remove(&id).unwrap_or_default())
                })
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use micold_core::coordination::unit::NewUnit;
    use micold_core::fleet::store::UnitStore as _;

    use super::*;
    use crate::coordination::units_store::SqlUnitStore;

    fn handle(dir: &std::path::Path) -> Arc<StoreHandle> {
        StoreHandle::open_sqlite(dir).unwrap()
    }

    fn store(dir: &std::path::Path) -> SqlCoordinatorStore {
        SqlCoordinatorStore::new(handle(dir), TenantId::default())
    }

    fn new(name: &str, projects: &[&str]) -> NewCoordinator {
        let projects = projects.iter().map(|p| (*p).to_owned()).collect();
        NewCoordinator::new(name, projects).unwrap()
    }

    fn exec(store: &SqlCoordinatorStore, sql: &'static str) {
        store
            .db
            .run(async { sqlx::query(sql).execute(store.db.pool()).await.map(|_| ()) })
            .unwrap();
    }

    fn count(store: &SqlCoordinatorStore, table: &'static str) -> i64 {
        let row: (i64,) = store
            .db
            .run(async {
                sqlx::query_as(&format!("SELECT count(*) FROM {table}"))
                    .fetch_one(store.db.pool())
                    .await
            })
            .unwrap();
        row.0
    }

    #[test]
    fn a_created_coordinator_reads_back_after_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let made = {
            let store = store(dir.path());
            store
                .create(new("api", &["b", "a"]), "client:owner")
                .unwrap()
        };
        assert_eq!(made.creator.as_deref(), Some("client:owner"));
        assert!(made.created_at > 0, "{made:?}");
        let reopened = store(dir.path());
        assert_eq!(reopened.get(&made.id).unwrap(), Some(made.clone()));
        assert_eq!(reopened.list().unwrap(), vec![made]);
    }

    /// #2811 FR-001: the four values survive a reopen; a set replaces them and the last one wins.
    #[test]
    fn choices_are_stored_with_the_coordinator_and_replaced_in_one_step() {
        let picks = |model: &str, effort: Option<&str>| {
            SessionPicks::stored(Some(model.to_owned()), effort.map(str::to_owned))
        };
        let first = CoordinatorChoices {
            own: picks("opus", Some("high")),
            workers: picks("sonnet", None),
        };
        let second = CoordinatorChoices {
            own: SessionPicks::default(),
            workers: picks("haiku", Some("low")),
        };
        let dir = tempfile::tempdir().unwrap();
        let (id, plain) = {
            let store = store(dir.path());
            let named = new("api", &["a"]).with_choices(first.clone());
            let made = store.create(named, "client:owner").unwrap();
            assert_eq!(made.choices, first);
            let plain = store.create(new("web", &[]), "client:owner").unwrap();
            (made.id, plain.id)
        };
        let store = store(dir.path());
        let read = |id: &CoordinatorId| store.get(id).unwrap().unwrap().choices;
        assert_eq!(read(&id), first);
        assert_eq!(read(&plain), CoordinatorChoices::default());
        let change = store.set_choices(&id, second.clone()).unwrap();
        assert_eq!((change.name.as_str(), change.changed()), ("api", true));
        assert_eq!((change.before, change.after), (first, second.clone()));
        assert!(!store.set_choices(&id, second.clone()).unwrap().changed());
        assert_eq!(read(&id), second);
        assert_eq!(read(&plain), CoordinatorChoices::default());
        assert_eq!(
            store.set_choices(&CoordinatorId::new("ghost"), second),
            Err(CoordinatorError::NotFound)
        );
        exec(&store, "UPDATE coordinators SET worker_model = 'a b'");
        assert!(read(&id).workers.model.is_default(), "no name any more");
    }

    #[test]
    fn a_project_removed_from_the_registry_keeps_its_id_in_the_selection() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        exec(
            &store,
            "INSERT INTO project_registry (tenant_id, identity, owner_user_id) \
             VALUES ('default','a','u1')",
        );
        let made = store.create(new("api", &["a"]), "client:owner").unwrap();
        exec(&store, "DELETE FROM project_registry WHERE identity = 'a'");
        assert_eq!(store.get(&made.id).unwrap().unwrap().projects, ["a"]);
        assert_eq!(count(&store, "coordinators"), 1, "the row is not cascaded");
    }

    #[test]
    fn a_duplicate_name_is_refused_with_no_rows() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        store.create(new("api", &["a"]), "client:owner").unwrap();
        assert_eq!(
            store.create(new("api", &["b"]), "client:operator"),
            Err(CoordinatorError::DuplicateName)
        );
        assert_eq!(
            (
                count(&store, "coordinators"),
                count(&store, "coordinator_projects")
            ),
            (1, 1)
        );
    }

    #[test]
    fn an_unknown_coordinator_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        assert_eq!(
            store.set_projects(&CoordinatorId::new("ghost"), vec!["a".into()]),
            Err(CoordinatorError::NotFound)
        );
        assert_eq!(store.get(&CoordinatorId::new("ghost")).unwrap(), None);
        assert_eq!(count(&store, "coordinator_projects"), 0);
    }

    #[test]
    fn an_over_limit_set_is_refused_with_the_selection_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let made = store.create(new("api", &["a"]), "client:owner").unwrap();
        let many: Vec<String> = (0..257).map(|i| format!("p{i}")).collect();
        assert_eq!(
            store.set_projects(&made.id, many),
            Err(CoordinatorError::Invalid("too_many_projects"))
        );
        assert_eq!(
            store.set_projects(&made.id, vec![String::new()]),
            Err(CoordinatorError::Invalid("invalid_project"))
        );
        assert_eq!(store.get(&made.id).unwrap().unwrap().projects, ["a"]);
    }

    #[test]
    fn a_failed_selection_insert_rolls_the_coordinator_row_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        exec(
            &store,
            "ALTER TABLE coordinator_projects RENAME TO coordinator_projects_gone",
        );
        let failed = store.create(new("api", &["a"]), "client:owner");
        assert!(
            matches!(failed, Err(CoordinatorError::Store(_))),
            "{failed:?}"
        );
        assert_eq!(count(&store, "coordinators"), 0);
    }

    #[test]
    fn concurrent_creates_of_one_name_yield_one_row() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(store(dir.path()));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let store = Arc::clone(&store);
                std::thread::spawn(move || store.create(new("api", &["a"]), "client:owner"))
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        assert_eq!(
            results.iter().filter(|r| r.is_ok()).count(),
            1,
            "{results:?}"
        );
        assert!(results
            .iter()
            .filter(|r| r.is_err())
            .all(|r| *r == Err(CoordinatorError::DuplicateName)));
        assert_eq!(count(&store, "coordinators"), 1);
    }

    #[test]
    fn concurrent_sets_leave_one_whole_list() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(store(dir.path()));
        let id = store.create(new("api", &[]), "client:owner").unwrap().id;
        let lists = [vec!["a".to_owned(), "b".to_owned()], vec!["c".to_owned()]];
        let threads: Vec<_> = lists
            .iter()
            .cloned()
            .map(|list| {
                let (store, id) = (Arc::clone(&store), id.clone());
                std::thread::spawn(move || {
                    for _ in 0..5 {
                        store.set_projects(&id, list.clone()).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let left = store.get(&id).unwrap().unwrap().projects;
        assert!(lists.contains(&left), "{left:?}");
    }

    #[test]
    fn an_empty_selection_is_accepted_on_create_and_set() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let made = store.create(new("api", &[]), "client:owner").unwrap();
        assert!(made.projects.is_empty());
        store.set_projects(&made.id, vec!["a".into()]).unwrap();
        let change = store.set_projects(&made.id, vec![]).unwrap();
        assert_eq!(
            (change.before, change.after),
            (vec!["a".to_owned()], vec![])
        );
        assert!(store.get(&made.id).unwrap().unwrap().projects.is_empty());
    }

    #[test]
    fn set_projects_returns_before_and_after_and_dedupes() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let made = store.create(new("api", &["a"]), "client:owner").unwrap();
        let change = store
            .set_projects(&made.id, vec!["b".into(), "a".into(), "b".into()])
            .unwrap();
        assert_eq!(change.before, ["a"]);
        assert_eq!(change.after, ["a", "b"]);
        assert_eq!(change.name, "api", "the name is read in the write");
        assert!(change.changed());
    }

    /// #2451 (FR-008): `implicit` keeps an empty selection; a set of it is refused, rows untouched.
    #[test]
    fn set_projects_of_the_implicit_coordinator_is_refused_reserved() {
        let dir = tempfile::tempdir().unwrap();
        let handle = handle(dir.path());
        SqlUnitStore::new(Arc::clone(&handle), TenantId::default())
            .ensure_coordinator()
            .unwrap();
        let store = SqlCoordinatorStore::new(handle, TenantId::default());
        assert_eq!(
            store.set_projects(&CoordinatorId::implicit(), vec!["a".into()]),
            Err(CoordinatorError::ReservedName)
        );
        assert_eq!(count(&store, "coordinator_projects"), 0);
    }

    #[test]
    fn ensure_coordinator_names_the_row_implicit_with_no_creator_and_a_unit_resolves_it() {
        let dir = tempfile::tempdir().unwrap();
        let handle = handle(dir.path());
        let units = SqlUnitStore::new(Arc::clone(&handle), TenantId::default());
        let coordinators = SqlCoordinatorStore::new(handle, TenantId::default());
        units.ensure_coordinator().unwrap();
        units.ensure_coordinator().unwrap();
        let unit = units
            .start_unit(NewUnit::new("remote:github.com/acme/tool", "w1", "d1").unwrap())
            .unwrap();
        let all = coordinators.list().unwrap();
        assert_eq!(all.len(), 1, "{all:?}");
        let implicit = &all[0];
        assert_eq!(implicit.id, CoordinatorId::implicit());
        assert_eq!(
            (implicit.name.as_str(), implicit.creator.as_ref()),
            ("implicit", None)
        );
        assert!(implicit.projects.is_empty());
        assert_eq!(unit.record.coordinator, implicit.id);
    }

    /// Two concurrent sets of one coordinator queue on the row lock: the second `before` is the
    /// first `after`. Needs a database: `MICOLD_TEST_POSTGRES_URL`, like the other Postgres tests.
    #[test]
    #[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
    fn postgres_concurrent_sets_chain_their_before_and_after() {
        let url = std::env::var("MICOLD_TEST_POSTGRES_URL").expect("MICOLD_TEST_POSTGRES_URL");
        let handle = StoreHandle::open_postgres(&url, None, 4).unwrap();
        let tenant = TenantId::new(Some(&format!("t-{}", uuid::Uuid::new_v4())));
        let store = Arc::new(SqlCoordinatorStore::new(handle, tenant));
        let id = store.create(new("api", &[]), "client:owner").unwrap().id;
        let threads: Vec<_> = [vec!["a".to_owned()], vec!["b".to_owned()]]
            .into_iter()
            .map(|list| {
                let (store, id) = (Arc::clone(&store), id.clone());
                std::thread::spawn(move || store.set_projects(&id, list).unwrap())
            })
            .collect();
        let mut changes: Vec<ProjectChange> =
            threads.into_iter().map(|t| t.join().unwrap()).collect();
        changes.sort_by_key(|c| c.before.len());
        assert!(changes[0].before.is_empty(), "{changes:?}");
        assert_eq!(changes[1].before, changes[0].after, "{changes:?}");
    }
}
