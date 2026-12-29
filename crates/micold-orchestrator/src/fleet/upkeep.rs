//! The loop that looks after the daemons by itself (#3074): what it sees goes through
//! `micold_core::fleet::upkeep`, and it carries out what that answers. It makes the user's daemon,
//! starts it again after a failure, and forgets a daemon that nobody saw for 30 days.
//!
//! A store or a cluster that does not answer makes it do nothing in that look.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::join_all;
use micold_core::access::enroll::CertState;
use micold_core::fleet::announce::EDGE_MCP;
use micold_core::fleet::provisioning::{KindSettings, ProvisionState, StateKind};
use micold_core::fleet::record::{DaemonRecord, Health, RecordKind};
use micold_core::fleet::store::{RegistryStore, StoreError};
use micold_core::fleet::upkeep::{Effect, Listed, Seen, Upkeep, UserRow};

use super::directory::{InProcess, LinkDirectory as _};
use super::provisioned_store::{Insert, MadeFor, ProvisionedRow};
use super::provisioning::audit::{ProvisionAction, BY_ITSELF};
use super::provisioning::{new_id, ProvisioningService, TargetState, PROVISIONED_ID_PREFIX};
use crate::coordination::service::CoordinationService;
use crate::platform::runtime::Shared;

/// How many characters of its id are in the name of a daemon it makes.
const NAME_DIGITS: usize = 4;

/// The registry that `store` holds, for the start at `now`. A record without a last-seen time comes
/// from before the upgrade that began to forget: it is last seen now, and that is saved, so that a
/// later start does not count its 30 days anew (FR-017).
pub(crate) fn load(store: &dyn RegistryStore, now: u64) -> Result<Vec<DaemonRecord>, StoreError> {
    let mut records = store.load()?;
    let mut stamped = false;
    for record in records.iter_mut().filter(|record| record.last_seen == 0) {
        record.last_seen = now;
        stamped = true;
    }
    if stamped {
        if let Err(error) = store.save(&records) {
            tracing::warn!(%error, "upkeep: the last-seen times of this start were not saved");
        }
    }
    Ok(records)
}

/// What it looks at and works through.
pub(crate) struct Loop {
    pub shared: Arc<Shared>,
    pub directory: Arc<InProcess>,
    /// None: no daemon is made here; stale ones are forgotten all the same.
    pub service: Option<Arc<ProvisioningService>>,
    /// None: this orchestrator has no coordinators.
    pub coordinators: Option<Arc<CoordinationService>>,
}

/// One look.
struct Look {
    seen: Seen,
    /// Every row, whoever it was made for.
    rows: Vec<ProvisionedRow>,
    records: Vec<DaemonRecord>,
    /// Whether the cluster answered for every daemon it was asked about.
    told: bool,
}

/// The detail last audited for each daemon: a try for the same cause is not audited again (FR-014).
type Audited = BTreeMap<String, String>;

impl Loop {
    /// Look every `every`, until the orchestrator stops. The first hour and the first minute count
    /// from this call, not from when the future is first polled.
    pub(crate) fn run(self, every: Duration) -> impl std::future::Future<Output = ()> + Send {
        let mut upkeep = Upkeep::new(self.shared.wall_secs());
        async move {
            let mut audited = Audited::new();
            let mut failing = false;
            let stopping = self.shared.shutdown().token().clone();
            while !stopping.is_cancelled() {
                match self.look(&upkeep).await {
                    Ok(look) => {
                        failing = false;
                        self.carry_out(&mut upkeep, &mut audited, look).await;
                    }
                    Err(error) if !failing => {
                        failing = true;
                        tracing::warn!(error, "upkeep: the daemons were not read; nothing is done");
                    }
                    Err(_) => {}
                }
                tokio::time::sleep(every).await;
            }
        }
    }

    async fn look(&self, upkeep: &Upkeep) -> Result<Look, String> {
        let now = self.shared.wall_secs();
        let revoked = self.revoked(now).await?;
        let (records, linked) = self.records();
        let listed: Vec<Listed> = records
            .iter()
            .map(|record| Listed {
                id: record.id.to_string(),
                last_seen: record.last_seen,
                linked: linked.contains(record.id.as_str()),
                self_run: !record.id.as_str().starts_with(PROVISIONED_ID_PREFIX),
                revoked: revoked.contains(record.id.as_str()),
                supported: !matches!(record.kind, RecordKind::Unsupported(_)),
            })
            .collect();
        let rows = match &self.service {
            Some(service) => service.list().await.map_err(|e| e.to_string())?,
            None => Vec::new(),
        };
        let (users, told) = self.users(&rows, &linked, &revoked).await?;
        let owned = if listed.iter().any(|daemon| upkeep.is_stale(daemon, now)) {
            self.owned(&rows).await
        } else {
            None
        };
        let offered = self
            .service
            .as_ref()
            .is_some_and(|s| s.user_daemon().is_some());
        Ok(Look {
            seen: Seen {
                now,
                offered: offered && told,
                listed,
                rows: users,
                owned,
            },
            rows,
            records,
            told,
        })
    }

    /// The listed daemons without the edges, whose life is their `Edge` resource's, and which of them
    /// are linked.
    fn records(&self) -> (Vec<DaemonRecord>, BTreeSet<String>) {
        let registry = self.shared.registry();
        let mut records = registry.list();
        records.retain(|record| !record.capabilities.contains(EDGE_MCP));
        let linked = records
            .iter()
            .filter(|record| record.health == Health::Online || registry.link_live(&record.id))
            .map(|record| record.id.to_string())
            .collect();
        (records, linked)
    }

    /// The daemons whose access was revoked.
    async fn revoked(&self, now: u64) -> Result<BTreeSet<String>, String> {
        let Some(enrollment) = self.shared.enrollment().cloned() else {
            return Ok(BTreeSet::new());
        };
        let states = tokio::task::spawn_blocking(move || enrollment.cert_states(now))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let revoked = states
            .into_iter()
            .filter(|(_, (state, _))| *state == CertState::Revoked);
        Ok(revoked.map(|(id, _)| id.to_string()).collect())
    }

    /// The rows made for a user, and whether the cluster answered for each it was asked about: one
    /// that should run and is not linked may be on a volume that lost its identity. An error when it
    /// was not read whose one is.
    async fn users(
        &self,
        rows: &[ProvisionedRow],
        linked: &BTreeSet<String>,
        revoked: &BTreeSet<String>,
    ) -> Result<(Vec<UserRow>, bool), String> {
        let Some(service) = &self.service else {
            return Ok((Vec::new(), true));
        };
        let users = rows.iter().filter(|row| row.made_for == MadeFor::Owner);
        let users = join_all(users.map(|row| async move {
            // A coordinator's daemon of before #2915 has no role in its row.
            let by_orchestrator = row.created_by == BY_ITSELF;
            if !by_orchestrator && service.read_owner_of(&row.id).await?.is_some() {
                return Ok(None);
            }
            let kind = row.state.kind();
            let ask = matches!(
                kind,
                StateKind::Running | StateKind::VersionMismatch | StateKind::Failed
            ) && !linked.contains(&row.id);
            let target = match ask {
                true => service.supervisor().target(&row.id).await,
                false => TargetState::Present,
            };
            let cause = match &row.state {
                ProvisionState::Failed { failure } => Some(failure.cause.clone()),
                _ => None,
            };
            let user = UserRow {
                id: row.id.clone(),
                state: kind,
                cause,
                attempt: row.attempt,
                by_orchestrator,
                created_at: row.created_at,
                updated_at: row.updated_at,
                revoked: revoked.contains(&row.id),
                emptied: target == TargetState::Emptied,
            };
            Ok(Some((user, target != TargetState::Unknown)))
        }))
        .await;
        let users = users.into_iter().collect::<Result<Vec<_>, String>>()?;
        let told = users.iter().flatten().all(|(_, told)| *told);
        let users = users.into_iter().flatten().map(|(user, _)| user).collect();
        Ok((users, told))
    }

    /// The daemons of the coordinators that exist and of their workers; `None` when that cannot be
    /// told (FR-019).
    async fn owned(&self, rows: &[ProvisionedRow]) -> Option<BTreeSet<String>> {
        let Some(coordination) = self.coordinators.clone() else {
            return Some(BTreeSet::new());
        };
        let read = move || coordination.coordinator_runtime.live();
        let live = match tokio::task::spawn_blocking(read).await {
            Ok(Ok(live)) => live,
            other => {
                tracing::warn!(
                    ?other,
                    "upkeep: the coordinators were not read; none is forgotten"
                );
                return None;
            }
        };
        let workers = rows.iter().filter(|row| match &row.made_for {
            MadeFor::Worker { coordinator } => live.iter().any(|c| c.coordinator == *coordinator),
            MadeFor::Coordinator | MadeFor::Owner => false,
        });
        let workers = workers.map(|row| row.id.clone());
        let own = live
            .iter()
            .filter_map(|coordinator| coordinator.instance.clone());
        Some(own.chain(workers).collect())
    }

    async fn carry_out(&self, upkeep: &mut Upkeep, audited: &mut Audited, look: Look) {
        audited.retain(|id, _| look.rows.iter().any(|row| row.id == *id));
        if let Some(service) = self.service.as_ref().filter(|_| look.told) {
            service.set_lost(look.seen.lost());
            // Before one is made: its pod holds the room the new one needs (#3156).
            for row in look.seen.rows.iter().filter(|row| row.emptied) {
                if service.supervisor().give_up_emptied(&row.id).await {
                    service.notify_changed();
                }
            }
        }
        for effect in upkeep.step(&look.seen) {
            let done = match &effect {
                Effect::Make => self.make(&look, audited).await,
                Effect::Start { id } => self.start(id, &look, audited).await,
                Effect::Forget { id } => self.forget(id, &look).await,
            };
            if let Err(error) = done {
                tracing::warn!(?effect, error, "upkeep: left for the next look");
            }
        }
    }

    /// Make the user's daemon and start it at once (FR-007).
    async fn make(&self, look: &Look, audited: &mut Audited) -> Result<(), String> {
        let (service, settings) = self.offered()?;
        let rows = look.rows.iter().map(|row| row.name.as_str());
        let names: BTreeSet<&str> = rows
            .chain(look.records.iter().map(|record| record.name.as_str()))
            .collect();
        let (id, name) = free_name(&names, new_id);
        let row = ProvisionedRow::added(id, name, settings, BY_ITSELF, service.now());
        let why = "by itself: no user's daemon exists".to_owned();
        service
            .audit_by_itself(ProvisionAction::Add, &row.id, why)
            .await
            .map_err(|e| e.to_string())?;
        match service.insert(row.clone()).await {
            Ok(Insert::Inserted) => {}
            Ok(Insert::NameTaken { .. }) => return Err("its name was taken meanwhile".to_owned()),
            Err(error) => return Err(error.to_string()),
        }
        tracing::info!(
            id = row.id,
            name = row.name,
            "upkeep: the user's daemon was made"
        );
        begin(service, &row, audited).await
    }

    /// Start `id` again (FR-012); one the orchestrator made with the settings the install has now.
    async fn start(&self, id: &str, look: &Look, audited: &mut Audited) -> Result<(), String> {
        let (service, settings) = self.offered()?;
        let row = look.rows.iter().find(|row| row.id == id);
        let row = row.ok_or("it is gone")?;
        if row.created_by == BY_ITSELF && row.settings != settings {
            let set = service.set_settings(id, settings).await;
            set.map_err(|e| e.to_string())?;
        }
        begin(service, row, audited).await
    }

    /// The service and the settings of the user's daemon.
    fn offered(&self) -> Result<(&ProvisioningService, KindSettings), String> {
        let service = self
            .service
            .as_deref()
            .ok_or("nothing is provisioned here")?;
        let settings = service
            .user_daemon()
            .ok_or("its kind is no longer offered")?;
        Ok((service, settings.clone()))
    }

    /// Take `id` off the list, as the Forget action does (FR-016); refused when it linked meanwhile.
    async fn forget(&self, id: &str, look: &Look) -> Result<(), String> {
        let record = look.records.iter().find(|record| record.id.as_str() == id);
        let record = record.ok_or("it is not listed")?;
        let forgotten = self.directory.forget_daemon(id).await;
        forgotten.map_err(|error| error.message)?;
        tracing::info!(
            id,
            name = record.name,
            last_seen = record.last_seen,
            "a daemon not seen for 30 days was forgotten"
        );
        Ok(())
    }
}

/// Audit the start of `row` unless it is the same try again (FR-014), and begin it.
async fn begin(
    service: &ProvisioningService,
    row: &ProvisionedRow,
    audited: &mut Audited,
) -> Result<(), String> {
    let detail = match &row.state {
        ProvisionState::Failed { failure } => format!("by itself: failed: {}", failure.cause),
        _ => "by itself".to_owned(),
    };
    if audited.get(&row.id) != Some(&detail) {
        service
            .audit_by_itself(ProvisionAction::Start, &row.id, detail.clone())
            .await
            .map_err(|e| e.to_string())?;
        audited.insert(row.id.clone(), detail);
    }
    let started = service.supervisor().start_by_itself(&row.id).await;
    service.notify_changed();
    started
        .map(|_| ())
        .map_err(|refusal| format!("{refusal:?}"))
}

/// An id and the name that goes with it, from `new_id`, whose name none of `taken` is.
fn free_name(taken: &BTreeSet<&str>, mut new_id: impl FnMut() -> String) -> (String, String) {
    loop {
        let id = new_id();
        let digits = id.strip_prefix(PROVISIONED_ID_PREFIX).unwrap_or(&id);
        let digits: String = digits.chars().take(NAME_DIGITS).collect();
        let name = format!("daemon-{digits}");
        if !taken.contains(name.as_str()) {
            return (id, name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_use_gives_another_id() {
        let mut ids = ["prov-aaaa1", "prov-aaaa2", "prov-bbbb3"].into_iter();
        let made = free_name(&BTreeSet::from(["daemon-aaaa", "build box"]), || {
            ids.next().unwrap().to_owned()
        });
        assert_eq!(made, ("prov-bbbb3".into(), "daemon-bbbb".into()));
    }
}
