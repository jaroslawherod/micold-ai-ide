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
        Self::dial(&orchestrator.socket, id, state, edit)
    }

    /// [`Self::link_announcing`], dialling `socket`: the orchestrator's, or one in front of it.
    pub fn link_at(
        socket: &Path,
        id: &str,
        state: Arc<DaemonState>,
        edit: impl FnOnce(&mut LinkAnnouncement),
    ) -> Self {
        Self::dial(socket, id, state, edit)
    }

    /// [`Self::link_announcing`], as an older daemon whose `Welcome` says `settings`: this build
    /// reports fixed values (#2999), an older one what its settings file holds. The frames pass
    /// through a relay that writes each of `settings` over the value the daemon sent.
    #[cfg(unix)]
    pub fn link_reporting(
        orchestrator: &Orchestrator,
        id: &str,
        state: Arc<DaemonState>,
        settings: serde_json::Value,
        edit: impl FnOnce(&mut LinkAnnouncement),
    ) -> Self {
        let socket = orchestrator.dir.path().join("older-daemon.sock");
        relay(&socket, &orchestrator.socket, move |msg| {
            if let Some(reported) = msg.pointer_mut("/Welcome/settings") {
                let reported = reported.as_object_mut().expect("settings by name");
                for (name, value) in settings.as_object().expect("settings by name") {
                    let old = reported.insert(name.clone(), value.clone());
                    assert!(old.is_some(), "a daemon reports no {name}");
                }
            }
            true
        });
        Self::dial(&socket, id, state, edit)
    }

    fn dial(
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

    /// [`Self::drop_link`], and wait until the task has ended. Dropping a `Daemon` leaves its task
    /// dialling, so one that is replaced must be ended first: else both claim its id on the next
    /// orchestrator, and the one refused does not try again within [`within`]'s deadline (#3346).
    /// The ended task has also taken its gateway out of the state.
    pub async fn end(self) {
        self.drop_link();
        within("the link ends", async {
            while !self.link.is_finished() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
    }
}

/// Relays each link that a daemon makes to `listen` on to `upstream`. `passes` may change what the daemon
/// says there, and says whether the orchestrator gets it.
#[cfg(unix)]
pub fn relay(
    listen: &Path,
    upstream: &Path,
    passes: impl Fn(&mut serde_json::Value) -> bool + Send + Sync + 'static,
) {
    relay::start(listen, upstream.to_owned(), Arc::new(passes));
}

/// The relay of [`relay()`].
#[cfg(unix)]
mod relay {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use bytes::Bytes;
    use futures_util::{SinkExt, StreamExt};
    use micold_core::platform::protocol::codec::raw_frame_codec;
    use micold_core::platform::protocol::envelope::HEADER_LEN;
    use micold_core::platform::protocol::routing::{
        control_body, control_payload, decode_routed_payload, encode_json_payload,
        encode_opaque_payload, RoutedBody,
    };
    use serde_json::Value;
    use tokio::net::{UnixListener, UnixStream};
    use tokio_util::codec::{FramedRead, FramedWrite};

    pub type Passes = Arc<dyn Fn(&mut Value) -> bool + Send + Sync>;

    pub fn start(listen: &Path, upstream: PathBuf, passes: Passes) {
        // One daemon that links again replaces its relay.
        let _ = std::fs::remove_file(listen);
        let listener = UnixListener::bind(listen).expect("the relay listens");
        tokio::spawn(async move {
            while let Ok((daemon, _)) = listener.accept().await {
                let Ok(orchestrator) = UnixStream::connect(&upstream).await else {
                    continue;
                };
                tokio::spawn(relay(daemon, orchestrator, Arc::clone(&passes)));
            }
        });
    }

    async fn relay(daemon: UnixStream, orchestrator: UnixStream, passes: Passes) {
        let (from_daemon, mut to_daemon) = daemon.into_split();
        let (mut from_orchestrator, to_orchestrator) = orchestrator.into_split();
        let mut frames = FramedRead::new(from_daemon, raw_frame_codec());
        let mut out = FramedWrite::new(to_orchestrator, raw_frame_codec());
        let up = async {
            while let Some(Ok(frame)) = frames.next().await {
                let frame = match seen(&frame, &passes) {
                    Some(changed) => changed,
                    None => Some(frame.freeze()),
                };
                if let Some(frame) = frame {
                    if out.send(frame).await.is_err() {
                        break;
                    }
                }
            }
        };
        // Either end closing ends the link, as without the relay.
        tokio::select! {
            () = up => {}
            _ = tokio::io::copy(&mut from_orchestrator, &mut to_daemon) => {}
        }
    }

    /// What goes on of `frame`, `Some(None)` for nothing; `None` for one that `passes` left as it was or that is
    /// no message.
    fn seen(frame: &[u8], passes: &Passes) -> Option<Option<Bytes>> {
        // The link's own messages have no route.
        let routed = decode_routed_payload(frame).ok();
        let said: Value = match routed.as_ref().map(|routed| &routed.body) {
            None => serde_json::from_slice(control_body(frame)?).ok()?,
            Some(RoutedBody::Opaque(inner)) => {
                serde_json::from_slice(inner.get(HEADER_LEN..)?).ok()?
            }
            Some(RoutedBody::Json(whole)) => {
                let mut whole: Value = serde_json::from_slice(whole).ok()?;
                whole.get_mut("msg")?.take()
            }
        };
        let mut msg = said.clone();
        if !passes(&mut msg) {
            return Some(None);
        }
        if msg == said {
            return None;
        }
        let plain = || control_payload(&msg).expect("encodes");
        let changed = match routed {
            None => plain(),
            Some(routed) => match routed.body {
                RoutedBody::Opaque(_) => encode_opaque_payload(&routed.header, &plain()),
                RoutedBody::Json(_) => encode_json_payload(&routed.header, &msg).expect("encodes"),
            },
        };
        Some(Some(changed.into()))
    }
}
