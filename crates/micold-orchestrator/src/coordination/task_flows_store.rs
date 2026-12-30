//! The flow each task got at its start (#3060, FR-015, migration 0047): one row for a task, written with
//! the claim that starts it and by nothing else.

use std::sync::Arc;

use micold_core::coordination::task_flow::{digest, PromptForm, TaskContext, TaskFlow};
use micold_core::coordination::work_order::TaskId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::platform::protocol::messages::TaskFlowRef;
use sqlx::{AnyConnection, Row};

use crate::platform::store::StoreHandle;

/// What the judge of a start fixed for the task: its flow, and the facts that go with it. Which start it
/// is stands in neither: the claim counts them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedFlow {
    /// The label of the harness repository.
    pub harness: String,
    /// The commit the files were read from.
    pub commit: String,
    /// The major version of the flow framework.
    pub framework: u32,
    /// The release that had it.
    pub release: String,
    /// The combined flow, as the framework wrote it.
    pub bundle: String,
    /// The facts of the task.
    pub context: TaskContext,
}

/// A flow without a step, whose worker follows the text of the project alone, for tests.
#[cfg(any(test, feature = "test-env"))]
pub const EMPTY_FLOW: &str = r#"{"format":1,"framework":1,"release":"0.0.0","commit":null,"preset":"light",
"worker_prompt":{"form":"replacement","text":"Work."},"index":"","actions":[],"agents":"{}","mcp":{},"files":{},"warnings":[]}"#;

#[cfg(any(test, feature = "test-env"))]
impl FixedFlow {
    /// A flow for a test of the board, which reads nothing of it.
    #[must_use]
    pub fn of_a_test() -> Self {
        Self {
            harness: "app".to_owned(),
            commit: "c0".to_owned(),
            framework: 1,
            release: "0.0.0".to_owned(),
            bundle: EMPTY_FLOW.to_owned(),
            context: TaskContext {
                format: 1,
                task: "t".to_owned(),
                start: 0,
                issue: None,
                labels: Vec::new(),
                fast_path: false,
                repositories: Vec::new(),
            },
        }
    }
}

/// A stored flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFlow {
    /// Which start of the task it is for, from 1.
    pub start: i64,
    /// The label of the harness repository at that start.
    pub harness: String,
    /// The commit the files were read from.
    pub commit: String,
    /// The major version of the flow framework.
    pub framework: i64,
    /// The release that had it.
    pub release: String,
    /// What names the flow with its facts.
    pub digest: String,
    /// The combined flow.
    pub bundle: String,
    /// The facts of the task, JSON.
    pub context: String,
    /// Unix seconds.
    pub created_at: i64,
}

/// A stored flow as the daemon that runs the task gets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandedFlow {
    /// What a session names it by.
    pub flow: TaskFlowRef,
    /// The combined flow, as it was stored.
    pub bundle: String,
    /// The facts of the task, as they were stored.
    pub context: String,
}

/// The stored flows of one tenant.
pub struct SqlTaskFlowsStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlTaskFlowsStore {
    /// The flows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    /// The flow of `task` for its daemon; `None` as [`Self::get`].
    pub fn handed(&self, task: &str) -> Result<Option<HandedFlow>, StoreError> {
        Ok(self.get(task)?.map(|stored| HandedFlow {
            flow: TaskFlowRef {
                task: TaskId::new(task),
                digest: stored.digest,
            },
            bundle: stored.bundle,
            context: stored.context,
        }))
    }

    /// Whether the worker of `task` goes by its flow: it has one, and no text of the project that replaces
    /// the instructions, since such a text says nothing of a flow (FR-017).
    pub fn leads(&self, task: &str) -> Result<bool, StoreError> {
        let flow = self.get(task)?;
        Ok(flow
            .and_then(|flow| TaskFlow::read(&flow.bundle).ok())
            .is_some_and(|flow| flow.worker_prompt.form != PromptForm::Replacement))
    }

    /// The flow of `task`; `None` for one that never started, or that started before there were flows.
    pub fn get(&self, task: &str) -> Result<Option<StoredFlow>, StoreError> {
        self.db.run(async {
            let row = sqlx::query(
                "SELECT start_no, harness, commit_sha, framework, release, digest, bundle, context, \
                 created_at FROM task_flows WHERE tenant_id = $1 AND task_id = $2",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            Ok(Some(StoredFlow {
                start: row.try_get("start_no")?,
                harness: row.try_get("harness")?,
                commit: row.try_get("commit_sha")?,
                framework: row.try_get("framework")?,
                release: row.try_get("release")?,
                digest: row.try_get("digest")?,
                bundle: row.try_get("bundle")?,
                context: row.try_get("context")?,
                created_at: row.try_get("created_at")?,
            }))
        })
    }
}

/// Stores `flow` as that of the next start of `task`, and forgets the steps of the last one, in the
/// caller's transaction.
pub(super) async fn write_in(
    conn: &mut AnyConnection,
    tenant: &str,
    task: &str,
    flow: FixedFlow,
    now: i64,
) -> Result<(), sqlx::Error> {
    super::task_steps_store::forget_in(conn, tenant, task).await?;
    let last: Option<i64> =
        sqlx::query_scalar("SELECT start_no FROM task_flows WHERE tenant_id = $1 AND task_id = $2")
            .bind(tenant.to_owned())
            .bind(task.to_owned())
            .fetch_optional(&mut *conn)
            .await?;
    let context = TaskContext {
        start: last.unwrap_or(0) + 1,
        ..flow.context
    };
    let start = context.start;
    let context = serde_json::to_string(&context).map_err(|e| sqlx::Error::Encode(e.into()))?;
    sqlx::query(
        "INSERT INTO task_flows (tenant_id, task_id, start_no, harness, commit_sha, framework, \
         release, digest, bundle, context, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         ON CONFLICT (tenant_id, task_id) DO UPDATE SET start_no = excluded.start_no, \
         harness = excluded.harness, commit_sha = excluded.commit_sha, \
         framework = excluded.framework, release = excluded.release, digest = excluded.digest, \
         bundle = excluded.bundle, context = excluded.context, created_at = excluded.created_at",
    )
    .bind(tenant.to_owned())
    .bind(task.to_owned())
    .bind(start)
    .bind(flow.harness)
    .bind(flow.commit)
    .bind(i64::from(flow.framework))
    .bind(flow.release)
    .bind(digest(&flow.bundle, &context))
    .bind(flow.bundle)
    .bind(context)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    Ok(())
}
