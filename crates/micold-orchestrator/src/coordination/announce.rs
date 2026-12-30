//! What a coordinator is told about room where every worker gets a pod of its own (#2915 FR-014,
//! research R7): a look at the tasks that can be started now, and what each of them was told. It
//! compares states and not changes, so a restart, a lost change and a limit that was raised while
//! the orchestrator was down need nothing of their own.

use std::collections::BTreeSet;
use std::sync::Arc;

use micold_core::coordination::coordinator_pod::TemplateSeen;
use micold_core::coordination::places::Asks;
use micold_core::coordination::queue::{auto_start_target, look, Looked};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::json;

use super::beside_store::{Beside, LastStart};
use super::board::{change_beside, Projects};
use super::daemons::SendPrompt;
use super::messages::{event, Pointer};
use super::queue::{candidate, internal, loaded, running_coordinators};
use super::worker_pods::WorkerPods;
use super::worker_pods_store::Cluster;
use crate::coordination::service::CoordinationService;

/// Seconds between two looks.
const EVERY: i64 = 10;

/// The looks of one orchestrator.
#[derive(Default)]
pub(super) struct Looks {
    last: Option<i64>,
}

impl Looks {
    /// Whether it is time to look, at `now`.
    pub(super) fn due(&self, now: i64) -> bool {
        self.last
            .is_none_or(|last| !(last..last + EVERY).contains(&now))
    }

    /// Look when it is time to. What could not be read is logged and looked at again.
    pub(super) async fn look(
        &mut self,
        pods: &WorkerPods,
        coordination: &Arc<CoordinationService>,
        directory: Arc<dyn SendPrompt>,
    ) {
        let now = coordination.now();
        if !self.due(now) {
            return;
        }
        // Without the template or the cluster nothing is known, so nothing is told or forgotten.
        let cluster = match pods.template().await {
            TemplateSeen::NotRead => return,
            TemplateSeen::Ready => match pods.cluster().await {
                Ok(cluster) => Some(cluster),
                Err(error) => {
                    tracing::warn!(%error, "announcements: the places were not read");
                    return;
                }
            },
            // It makes no workers: a start would be refused.
            TemplateSeen::Keep | TemplateSeen::Missing => None,
        };
        self.last = Some(now);
        let (store, directory) = (Arc::clone(coordination), directory);
        let handle = tokio::runtime::Handle::current();
        let told = tokio::task::spawn_blocking(move || {
            let room = || -> Result<bool, CoordinatorCallError> {
                let Some(cluster) = &cluster else {
                    return Ok(false);
                };
                place_free(&store, cluster)
            };
            let pointers = room().and_then(|room| announce(&store, room))?;
            if !pointers.is_empty() {
                store.messages_changed();
            }
            let left =
                super::coordinator_calls::deliver_pointers(&store, &*directory, &handle, &pointers);
            store.outbox.park(store.now(), left);
            Ok::<_, CoordinatorCallError>(())
        })
        .await;
        match told {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                self.last = None;
                tracing::warn!(code = %error.code, "announcements: not looked: {}", error.message);
            }
            Err(error) => tracing::warn!(%error, "announcements: the look broke off"),
        }
    }
}

/// Whether a worker gets a place now. **Blocking.**
fn place_free(
    coordination: &CoordinationService,
    cluster: &Cluster,
) -> Result<bool, CoordinatorCallError> {
    let book = coordination.worker_pods.book(cluster).map_err(internal)?;
    // What is kept for a worker that comes back is kept from every task but a first one (#2968),
    // which the board tells apart ([`micold_core::coordination::board::PoolRoom::reserved`]).
    let first = coordination.queue.has_first().map_err(internal)?;
    Ok(book.judge(Asks::Worker { first }).is_ok())
}

/// Whether nothing is started or announced yet, after a start without room. **Blocking.**
fn quiet(coordination: &CoordinationService) -> Result<bool, CoordinatorCallError> {
    let until = coordination.worker_pods.quiet_until().map_err(internal)?;
    Ok(until.is_some_and(|until| coordination.now() < until))
}

/// Whether auto-start (#2910) may start a worker in a pod of its own now: exactly when a coordinator
/// would be told of room. What cannot be read is no room.
pub(super) async fn room_to_start(
    pods: &WorkerPods,
    coordination: &Arc<CoordinationService>,
) -> bool {
    if pods.template().await != TemplateSeen::Ready {
        return false;
    }
    let Ok(cluster) = pods.cluster().await else {
        return false;
    };
    let store = Arc::clone(coordination);
    tokio::task::spawn_blocking(move || Ok(!quiet(&store)? && place_free(&store, &cluster)?))
        .await
        .is_ok_and(|room: Result<bool, CoordinatorCallError>| room.unwrap_or(false))
}

/// Tells each coordinator what it can start and was not told of, each in one transaction with the
/// memory of it. `room`: a worker gets a place now. The pointers to type. **Blocking.**
fn announce(
    coordination: &CoordinationService,
    room: bool,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let env = coordination.queue_env();
    let running = running_coordinators(coordination)?;
    let quiet = quiet(coordination)?;
    let mut unread = BTreeSet::new();
    for coordinator in &running {
        let all = env.messages.list(coordinator).map_err(internal)?;
        let open = all.iter().any(|(m, s)| {
            m.message.event_type.as_deref() == Some(CoordinatorEvent::CapacityFree.as_str())
                && s.acked_at.is_none()
        });
        if open {
            unread.insert(coordinator.clone());
        }
    }
    let loaded = loaded(&env)?;
    let tasks: Vec<Looked<'_>> = loaded
        .tasks
        .iter()
        .map(|t| Looked {
            task: &t.task,
            fast_path: t.fast_path,
            failed: t.held || t.last_start == Some(LastStart::Failed),
            auto: auto_start_target(&running, &loaded.board, &candidate(t)).is_some(),
            told: t.told_at.is_some(),
        })
        .collect();
    let seen = look(&running, &loaded.board, &tasks, room, quiet, &unread);
    let mut pointers = Vec::new();
    let mut store = |beside: &Beside| -> Result<(), CoordinatorCallError> {
        // `None`: a task was started meanwhile, and the next look judges again.
        if let Some(((), new)) =
            change_beside(&env, &Projects::default(), None, beside, None, |_| ())?
        {
            pointers.extend(new);
        }
        Ok(())
    };
    if !seen.forgotten.is_empty() {
        store(&Beside {
            forgotten: seen.forgotten,
            ..Beside::default()
        })?;
    }
    for (coordinator, list) in seen.told {
        store(&Beside {
            messages: vec![event(
                &coordinator,
                None,
                &format!(
                    "{}:{coordinator}:t{}",
                    CoordinatorEvent::CapacityFree.as_str(),
                    env.now
                ),
                CoordinatorEvent::CapacityFree,
                "capacity free: you can start a queued task",
                &json!({ "tasks": list }).to_string(),
            )],
            told: list.into_iter().map(|t| t.id).collect(),
            ..Beside::default()
        })?;
    }
    Ok(pointers)
}
