//! What a coordinator is told about room where every worker gets a pod of its own (#2915 FR-014,
//! research R7): a look at the tasks that can be started now, and what each of them was told. It
//! compares states and not changes, so a restart, a lost change and a limit that was raised while
//! the orchestrator was down need nothing of their own.

use std::sync::Arc;

use micold_core::coordination::coordinator_pod::TemplateSeen;
use micold_core::coordination::places::Asks;
use micold_core::coordination::queue::{
    auto_start_target, look, Looked, OpenOffer, Room, TaskSummary,
};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::json;

use super::beside_store::{Beside, LastStart};
use super::board::{change_beside, Projects};
use super::daemons::SendPrompt;
use super::messages::{event, Pointer};
use super::queue::{candidate, internal, loaded, running_coordinators, QueueEnv};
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
        // Without the template or the cluster nothing is known about room: nothing is told, and
        // what was told or offered is judged by the tasks alone (#3230).
        let cluster = match pods.template().await {
            TemplateSeen::NotRead => Places::NotRead,
            TemplateSeen::Ready => match pods.cluster().await {
                Ok(cluster) => Places::Read(cluster),
                Err(error) => {
                    tracing::warn!(%error, "announcements: the places were not read");
                    Places::NotRead
                }
            },
            // It makes no workers: a start would be refused.
            TemplateSeen::Keep | TemplateSeen::Missing => Places::None,
        };
        self.last = Some(now);
        let (store, directory) = (Arc::clone(coordination), directory);
        let handle = tokio::runtime::Handle::current();
        let told = tokio::task::spawn_blocking(move || {
            let room = || -> Result<Room, CoordinatorCallError> {
                Ok(match &cluster {
                    Places::NotRead => Room::Unknown,
                    Places::None => Room::Full,
                    Places::Read(cluster) if !place_free(&store, cluster)? => Room::Full,
                    // After a start without room, room that is seen is not trusted yet.
                    Places::Read(_) if quiet(&store)? => Room::Unknown,
                    Places::Read(_) => Room::Free,
                })
            };
            let (pointers, withdrew) = room().and_then(|room| announce(&store, room))?;
            if withdrew || !pointers.is_empty() {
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

/// What could be read of the places for workers.
enum Places {
    /// Nothing: the template or the cluster was not read.
    NotRead,
    /// There are none, as no worker is made.
    None,
    /// The cluster.
    Read(Cluster),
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

/// The `capacity_free`s of `coordinator` that are neither acknowledged nor withdrawn, each with
/// the tasks in its body. **Blocking.**
pub(super) fn open_offers(
    env: &QueueEnv<'_>,
    coordinator: &str,
) -> Result<Vec<OpenOffer>, CoordinatorCallError> {
    #[derive(serde::Deserialize)]
    struct Body {
        tasks: Vec<TaskSummary>,
    }
    let all = env.messages.list(coordinator).map_err(internal)?;
    Ok(all
        .into_iter()
        .filter(|(m, s)| {
            m.message.event_type.as_deref() == Some(CoordinatorEvent::CapacityFree.as_str())
                && s.acked_at.is_none()
                && s.withdrawn_at.is_none()
        })
        .map(|(m, _)| OpenOffer {
            message: m.id,
            coordinator: coordinator.to_owned(),
            tasks: serde_json::from_str::<Body>(&m.message.body)
                .map(|b| b.tasks.into_iter().map(|t| t.id).collect())
                .unwrap_or_default(),
        })
        .collect())
}

/// Tells each coordinator what it can start and was not told of, each in one transaction with the
/// memory of it, and takes back the offers that no longer hold (#3230). The pointers to type, and
/// whether an offer was withdrawn. **Blocking.**
fn announce(
    coordination: &CoordinationService,
    room: Room,
) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    let env = coordination.queue_env();
    let running = running_coordinators(coordination)?;
    let mut open = Vec::new();
    for coordinator in &running {
        open.extend(open_offers(&env, coordinator)?);
    }
    let mut rows = coordination.offers.rows().map_err(internal)?;
    rows.retain(|row| running.contains(&row.coordinator));
    let loaded = loaded(&env)?;
    let tasks: Vec<Looked<'_>> = loaded
        .tasks
        .iter()
        .map(|t| Looked {
            task: &t.task,
            fast_path: t.fast_path,
            failed: t.held || t.last_start == Some(LastStart::Failed),
            auto: auto_start_target(&running, &loaded.board, &candidate(&loaded, t)).is_some(),
            told: t.told_at.is_some(),
        })
        .collect();
    let seen = look(&running, &loaded.board, &tasks, room, &open, &rows);
    let withdrew = !seen.offers.withdrawn.is_empty();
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
    let judged = Beside {
        forgotten: seen.forgotten,
        offers: seen.offers,
        ..Beside::default()
    };
    if !judged.is_empty() {
        store(&judged)?;
    }
    if !seen.covered.is_empty() {
        // Already offered and left unused: it counts as told.
        store(&Beside {
            told: seen.covered,
            ..Beside::default()
        })?;
    }
    for (coordinator, list) in seen.told {
        let request = format!(
            "{}:{coordinator}:t{}",
            CoordinatorEvent::CapacityFree.as_str(),
            env.now
        );
        let mut offered = offer(&coordinator, &request, &list);
        offered.told = list.into_iter().map(|t| t.id).collect();
        store(&offered)?;
    }
    Ok((pointers, withdrew))
}

/// The `capacity_free` that offers `list` to `coordinator` under `request`, with its rows in the
/// memory of offers (#3230).
pub(super) fn offer(coordinator: &str, request: &str, list: &[TaskSummary]) -> Beside {
    Beside {
        messages: vec![event(
            coordinator,
            None,
            request,
            CoordinatorEvent::CapacityFree,
            "capacity free: you can start a queued task",
            &json!({ "tasks": list }).to_string(),
        )],
        offered: vec![(
            request.to_owned(),
            list.iter().map(|t| (t.id.clone(), t.target)).collect(),
        )],
        ..Beside::default()
    }
}
