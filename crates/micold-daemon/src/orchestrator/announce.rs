//! What a coordinator is told about room where every worker gets a pod of its own (#2915 FR-014,
//! research R7): a look at the tasks that can be started now, and what each of them was told. It
//! compares states and not changes, so a restart, a lost change and a limit that was raised while
//! the orchestrator was down need nothing of their own.

use std::collections::BTreeSet;
use std::sync::Arc;

use micold_core::orchestrator::coordinator_pod::TemplateSeen;
use micold_core::orchestrator::places::Asks;
use micold_core::orchestrator::queue::{look, Looked, CAPACITY_FREE_EVENT};
use micold_core::protocol::messages::CoordinatorCallError;
use serde_json::json;

use super::board::{change_beside, Projects};
use super::db::beside::{Beside, LastStart};
use super::directory::LinkDirectory;
use super::messages::{event, Pointer};
use super::queue::{internal, loaded, running_coordinators};
use super::tokens::TokenService;
use super::worker_pods::WorkerPods;

/// Seconds between two looks.
const EVERY: i64 = 10;

/// The looks of one orchestrator.
#[derive(Default)]
pub(super) struct Looks {
    last: Option<i64>,
}

impl Looks {
    /// Look when it is time to. What could not be read is logged and looked at again.
    pub(super) async fn look(
        &mut self,
        pods: &WorkerPods,
        tokens: &Arc<TokenService>,
        directory: &Arc<dyn LinkDirectory>,
    ) {
        let now = tokens.now();
        if self
            .last
            .is_some_and(|last| (last..last + EVERY).contains(&now))
        {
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
        let (store, directory) = (Arc::clone(tokens), Arc::clone(directory));
        let handle = tokio::runtime::Handle::current();
        let told = tokio::task::spawn_blocking(move || {
            let room = || -> Result<bool, CoordinatorCallError> {
                let Some(cluster) = &cluster else {
                    return Ok(false);
                };
                let book = store.worker_pods.book(cluster).map_err(internal)?;
                Ok(book.judge(Asks::Worker).is_ok())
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

/// Tells each coordinator what it can start and was not told of, each in one transaction with the
/// memory of it. `room`: a worker gets a place now. The pointers to type. **Blocking.**
fn announce(tokens: &TokenService, room: bool) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let env = tokens.queue_env();
    let running = running_coordinators(tokens)?;
    let quiet = tokens
        .worker_pods
        .quiet_until()
        .map_err(internal)?
        .is_some_and(|until| env.now < until);
    let mut unread = BTreeSet::new();
    for coordinator in &running {
        let all = env.messages.list(coordinator).map_err(internal)?;
        let open = all.iter().any(|(m, s)| {
            m.message.event_type.as_deref() == Some(CAPACITY_FREE_EVENT) && s.acked_at.is_none()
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
            failed: t.last_start == Some(LastStart::Failed),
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
                None,
                &format!("{CAPACITY_FREE_EVENT}:{coordinator}:t{}", env.now),
                CAPACITY_FREE_EVENT,
                "capacity free: you can start a queued task",
                &json!({ "tasks": list }).to_string(),
            )],
            told: list.into_iter().map(|t| t.id).collect(),
            ..Beside::default()
        })?;
    }
    Ok(pointers)
}
