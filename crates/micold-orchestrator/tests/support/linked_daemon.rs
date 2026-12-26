//! A real daemon linked to a test orchestrator (#1726): its state, served through its own link
//! task as `micold-daemon` serves it. Shared by the `orchestrator_route` and `orchestrator` suites;
//! each declares the `support` module (`tests/orchestrator/support.rs`) at its root.
#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::announce::LinkAnnouncement;
use micold_core::fleet::dial::LinkStatus;
use micold_core::platform::daemon_config;
use micold_daemon::fleet::orchestrator_link::facts::FactsTiming;
use micold_daemon::fleet::orchestrator_link::{announcement, spawn_timed, spawn_with, LinkHandle};
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

use crate::support::{record_when, within, Orchestrator};

/// A real daemon linked to the orchestrator: its state and its link task.
pub struct Daemon {
    pub id: String,
    pub state: Arc<DaemonState>,
    pub link: LinkHandle,
}

/// The configuration of a host daemon named `id` that dials `socket`.
pub fn config(id: &str, socket: &Path) -> Arc<daemon_config::DaemonConfig> {
    let text = format!(
        "schema = 1\n[daemon]\nname = \"Daemon {id}\"\nid = \"{id}\"\nkind = \"kubernetes\"\n\
         [orchestrator_link]\nenabled = true\nsocket = \"{}\"\n",
        socket.display()
    );
    Arc::new(
        daemon_config::parse(&text, "daemon.toml")
            .unwrap_or_else(|errors| panic!("a valid test config: {errors:#?}")),
    )
}

impl Daemon {
    /// Start daemon `id` and wait until the orchestrator lists it online.
    pub async fn start(orchestrator: &Orchestrator, id: &str) -> Self {
        let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
        let daemon = Self::link_state(orchestrator, id, state);
        daemon.listed_online(orchestrator).await;
        daemon
    }

    /// Link `state` as daemon `id`, without waiting.
    pub fn link_state(orchestrator: &Orchestrator, id: &str, state: Arc<DaemonState>) -> Self {
        Self::link_announcing(orchestrator, id, state, |_| {})
    }

    /// [`Self::link_state`], announcing what `edit` makes of this build's announcement: an older
    /// daemon's version or capabilities (#2126).
    pub fn link_announcing(
        orchestrator: &Orchestrator,
        id: &str,
        state: Arc<DaemonState>,
        edit: impl FnOnce(&mut LinkAnnouncement),
    ) -> Self {
        Self::link_at(&orchestrator.socket, id, state, edit)
    }

    /// [`Self::link_announcing`], dialling `socket`: the orchestrator's, or one in front of it.
    pub fn link_at(
        socket: &Path,
        id: &str,
        state: Arc<DaemonState>,
        edit: impl FnOnce(&mut LinkAnnouncement),
    ) -> Self {
        let config = config(id, socket);
        let mut announced = announcement(&config);
        edit(&mut announced);
        let link =
            spawn_with(&config, announced, Some(Arc::clone(&state))).expect("the link is enabled");
        Self {
            id: id.to_owned(),
            state,
            link,
        }
    }

    /// [`Self::link_state`], reporting its facts on `timing` (#2452), announcing what `edit` makes of
    /// this build's announcement.
    pub fn link_timed(
        orchestrator: &Orchestrator,
        id: &str,
        state: Arc<DaemonState>,
        timing: FactsTiming,
        edit: impl FnOnce(&mut LinkAnnouncement),
    ) -> Self {
        let config = config(id, &orchestrator.socket);
        let mut announced = announcement(&config);
        edit(&mut announced);
        let link = spawn_timed(&config, announced, Some(Arc::clone(&state)), timing)
            .expect("the link is enabled");
        Self {
            id: id.to_owned(),
            state,
            link,
        }
    }

    pub async fn listed_online(&self, orchestrator: &Orchestrator) {
        record_when(orchestrator, &self.id, |r| r["health"] == "online").await;
        within("the link settles", async {
            while self.link.status() != LinkStatus::Linked {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
    }

    /// Drop the link as a crash would: the task and its socket go, the state stays.
    pub fn drop_link(&self) {
        self.link.abort();
    }
}
