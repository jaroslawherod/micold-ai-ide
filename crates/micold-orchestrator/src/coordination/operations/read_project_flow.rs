//! `get_project_flow` (#3061 US3): what the next task of a project runs, read as a start reads it
//! (FR-019 to FR-024). It stores nothing and runs only the framework's own check.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use micold_core::coordination::coordinator_pod::TemplateSeen;
use micold_core::coordination::project_flow::shown;
use micold_core::platform::client_api::flow_refusal::{FlowRefusal, FlowUnread};
use micold_core::platform::client_api::project_flow::ProjectFlow;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use tokio::time::{timeout_at, Instant};

use crate::coordination::coordinator_calls::{internal, CallRefusal};
use crate::coordination::project_flow::{combined_flow, variables_of, Bounds};
use crate::coordination::service::CoordinationService;
use crate::coordination::worker_settings;
use crate::workspaces::projects_store::ProjectRow;

/// Longest a request takes, its wait for its turn included.
const LIMIT: Duration = Duration::from_secs(10);
/// What of it is left for the answer to travel, and before that for the check of the files.
const FOR_THE_ANSWER: Duration = Duration::from_millis(500);
const FOR_THE_CHECK: Duration = Duration::from_secs(1);
/// The least time a reading needs, GitHub and the check together: a turn that comes later than that before
/// the end is not taken, and says so instead of blaming GitHub for what the wait took (SC-008).
const LEAST_TO_READ: Duration = Duration::from_secs(4);
/// How many readings run at once: each asks GitHub and starts a check of its own.
pub(crate) const AT_ONCE: usize = 2;

impl CoordinationService {
    /// The flow of `project`, or why there is none. `not_found` for a project that is not registered.
    pub(crate) async fn project_flow(
        self: Arc<Self>,
        project: String,
    ) -> Result<ProjectFlow, CoordinatorCallError> {
        run(self, project).await
    }
}

async fn run(
    coordination: Arc<CoordinationService>,
    project: String,
) -> Result<ProjectFlow, CoordinatorCallError> {
    let end = Instant::now() + LIMIT - FOR_THE_ANSWER;
    let listed = Arc::clone(&coordination);
    let rows = tokio::task::spawn_blocking(move || listed.projects().rows.list())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let row = rows.iter().find(|row| row.identity == project);
    let row = row.ok_or(CallRefusal::NotFound)?.clone();
    let turns = Arc::clone(&coordination.flow_readings);
    let Ok(turn) = timeout_at(end - LEAST_TO_READ, turns.acquire_owned()).await else {
        return Ok(still_being_read());
    };
    let turn = turn.map_err(internal)?;
    let variables = variables(&coordination, &row, end - FOR_THE_CHECK).await;
    let read = tokio::task::spawn_blocking(move || {
        let bounds = Bounds {
            github: (end - FOR_THE_CHECK).into_std(),
            check: Some(end.into_std()),
        };
        let read = read(&coordination, &rows, &row, variables.as_deref(), bounds);
        drop(turn);
        read
    });
    read.await.map_err(internal)
}

fn still_being_read() -> ProjectFlow {
    ProjectFlow::Unreadable {
        reason: FlowUnread::StillBeingRead,
        detail: "the flows of other projects were still being read".to_owned(),
    }
}

/// The names of the variables that a worker of `row` has, when they are known: with workers in pods,
/// as a start there takes them. What cannot be read leaves them unknown, so that no variable is called
/// missing that a worker may well have.
async fn variables(
    coordination: &Arc<CoordinationService>,
    row: &ProjectRow,
    until: Instant,
) -> Option<Vec<String>> {
    let pods = coordination.worker_service()?;
    let both = async {
        tokio::join!(
            pods.template_and_variables(),
            worker_settings::for_start(coordination, Some(&row.identity))
        )
    };
    let ((template, of_template), settings) = timeout_at(until, both).await.ok()?;
    let settings = settings.ok()?;
    let read = matches!(template, TemplateSeen::Ready | TemplateSeen::Keep);
    read.then(|| variables_of(row, &of_template, settings.as_ref()))
}

/// The reading itself. **Blocking**, not past `bounds`.
fn read(
    coordination: &CoordinationService,
    rows: &[ProjectRow],
    row: &ProjectRow,
    variables: Option<&[String]>,
    bounds: Bounds,
) -> ProjectFlow {
    let none = BTreeMap::new();
    let of = (rows, row);
    let mut done = |_: &str| {};
    let combined = combined_flow(coordination, of, variables, (&none, bounds), &mut done);
    let combined = match combined {
        Ok(combined) => combined,
        Err(refused) => return refused.into(),
    };
    let shown = shown(
        *combined.flow,
        combined.commit,
        combined.harness,
        combined.has_files,
    );
    shown.unwrap_or_else(|error| {
        tracing::warn!(%error, "flow: a step of the combined flow cannot be read");
        FlowRefusal::Unreadable {
            reason: FlowUnread::CheckFailed,
            detail: format!("the check's answer cannot be used: {error}"),
        }
        .into()
    })
}
