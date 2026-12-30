//! The orchestrator's own list (#1726 FR-001, FR-002, research R4): every linked daemon asked in
//! parallel, each under [`LIST_DEADLINE`], and the answers merged by the pure `merge_lists`. A
//! daemon the registry calls offline or out of date is named without asking.
//!
//! Each online daemon is asked the way any client asks it: the orchestrator opens a conversation
//! of its own on the daemon's link, says `Hello`, and reads the catalogue the `Welcome` carries.
//! The conversation ends as soon as the answer (or the deadline) is in, so the rows are always the
//! daemon's current truth and nothing is cached.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::join_all;
use micold_core::fleet::list_merge::{merge_lists, DaemonAnswer, Merged};
use micold_core::fleet::record::Health;
use micold_core::fleet::route::{ClientId, ClientKey};
use micold_core::platform::protocol::messages::{
    CatalogSnapshot, ClientInstance, ClientMsg, DaemonMsg, DaemonSettings, ListRows, WireLifecycle,
};
use micold_core::platform::protocol::routing::{
    control_body, control_payload, decode_routed_payload, encode_opaque_payload, ConnectionId,
    ListKind, MissingReason, RoutedBody, RoutedHeader, Sequence, StreamEndReason, WireDaemonId,
};
use micold_core::platform::protocol::version::{
    BUILD_FINGERPRINT, PACKAGE_VERSION, PROTOCOL_VERSION, SCHEMA_HASH,
};
use micold_core::sessions::plan_usage::UsageReading;
use tokio::sync::mpsc;

use super::hub::{Opened, WRITER_QUEUE};
use super::watch::{Rows, Watches};
use crate::platform::runtime::Shared;

/// How long one daemon has to answer a list (FR-002: the whole list answers within 2.5 s).
pub const LIST_DEADLINE: Duration = Duration::from_secs(2);
/// How long a Claude sign-in check may take, its own 10 s timeout and the round trip included.
pub const CLAUDE_CHECK_DEADLINE: Duration = Duration::from_secs(15);

/// The merged `kind` list of every daemon the registry knows.
pub async fn gather(shared: &Arc<Shared>, kind: ListKind) -> Merged {
    gather_watched(shared, kind, None).await
}

/// [`gather`], reading each online daemon's projects from its watch when `watches` is given
/// (BUG-2213): a daemon with no rows from a watch is asked once instead.
pub async fn gather_watched(
    shared: &Arc<Shared>,
    kind: ListKind,
    watches: Option<&Watches>,
) -> Merged {
    let records = shared.registry().list();
    let asks = records.into_iter().map(|record| async move {
        let answer = match record.health {
            Health::Offline => Err(MissingReason::Offline),
            Health::NeedsUpdate => Err(MissingReason::NeedsUpdate),
            Health::Online => {
                tokio::time::timeout(LIST_DEADLINE, answer(shared, &record.id, kind, watches))
                    .await
                    .unwrap_or(Err(MissingReason::Timeout))
            }
        };
        (record.id, answer) as DaemonAnswer
    });
    merge_lists(kind, join_all(asks).await)
}

/// One online daemon's `kind` rows: from its watch for projects, else by asking.
async fn answer(
    shared: &Arc<Shared>,
    daemon: &WireDaemonId,
    kind: ListKind,
    watches: Option<&Watches>,
) -> Result<ListRows, MissingReason> {
    if let (Some(watches), ListKind::Projects) = (watches, kind) {
        match watches.rows(daemon).await {
            Rows::Held(rows) => return Ok(ListRows::Projects(rows)),
            // The watch is reopening: nothing to ask, the previous rows stay.
            Rows::Reopening => return Err(MissingReason::Error("watch reopening".to_owned())),
            // The snapshot keeps a coordinator's state area, as the watch does (#2778 D18).
            Rows::Ask => return ask_rows(shared, daemon, kind, Areas::Keep).await,
        }
    }
    ask(shared, daemon, kind).await
}

/// The orchestrator's `Hello` to a daemon it lists (it holds no token).
fn hello(build: &str) -> ClientMsg {
    ClientMsg::Hello {
        protocol_version: PROTOCOL_VERSION,
        schema_hash: SCHEMA_HASH,
        client_build: build.to_owned(),
        client_instance: ClientInstance::current(),
        client_package_version: PACKAGE_VERSION.to_owned(),
        auth_token: None,
        client_fingerprint: BUILD_FINGERPRINT.to_owned(),
        require_fingerprint_match: false,
    }
}

/// Ask `daemon` for its `kind` rows: `Hello` on a conversation of the orchestrator's own, rows
/// from the `Welcome`.
pub(crate) async fn ask(
    shared: &Arc<Shared>,
    daemon: &WireDaemonId,
    kind: ListKind,
) -> Result<ListRows, MissingReason> {
    ask_rows(shared, daemon, kind, Areas::Drop).await
}

/// Whether a coordinator's state area stays in a daemon's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Areas {
    /// The client snapshot: the area's own session reaches the client, tagged (#2778 D18).
    Keep,
    /// Every other list: the area is no project the user lists (#2460 FR-018).
    Drop,
}

/// [`ask`], keeping or dropping the state areas as `areas` says.
async fn ask_rows(
    shared: &Arc<Shared>,
    daemon: &WireDaemonId,
    kind: ListKind,
    areas: Areas,
) -> Result<ListRows, MissingReason> {
    converse(shared, daemon, None, |msg| match msg {
        DaemonMsg::Welcome { catalog, .. } => Some(rows_of(kind, catalog, areas)),
        _ => None,
    })
    .await
}

/// Which of a daemon's sessions a probe counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Probed {
    /// Every session it holds, ended ones too: a replace or a stop must not tear down an
    /// interrupted-resumable session unconfirmed (#1957, FR-007a; review A2 M3 F1).
    Every,
    /// Only the sessions that run or are about to: the watch that tells a coordinator's session
    /// ended (#2460 FR-009; review A M3 F6).
    Live,
}

/// The ids of the sessions `daemon` holds, a coordinator's in its state area too (#2460 FR-009:
/// the probe that tells a coordinator's session ended must see it), from the `Welcome`.
pub(crate) async fn session_ids(
    shared: &Arc<Shared>,
    daemon: &WireDaemonId,
    probed: Probed,
) -> Result<Vec<String>, MissingReason> {
    converse(shared, daemon, None, |msg| match msg {
        DaemonMsg::Welcome { catalog, .. } => Some(ids_of(
            catalog
                .projects
                .into_iter()
                .flat_map(|p| p.sessions)
                .map(|s| (s.id.to_string(), s.lifecycle)),
            probed,
        )),
        _ => None,
    })
    .await
}

/// The ids among `sessions` that `probed` counts, in order.
fn ids_of(
    sessions: impl IntoIterator<Item = (String, WireLifecycle)>,
    probed: Probed,
) -> Vec<String> {
    sessions
        .into_iter()
        .filter(|(_, lifecycle)| probed == Probed::Every || hosts(lifecycle))
        .map(|(id, _)| id)
        .collect()
}

/// Whether a session in `lifecycle` runs, or is about to (review A M3 F6): an exited, failed or
/// interrupted one is a session that ended (FR-009).
fn hosts(lifecycle: &WireLifecycle) -> bool {
    !matches!(
        lifecycle,
        WireLifecycle::Idle | WireLifecycle::Failed { .. } | WireLifecycle::InterruptedResumable
    )
}

/// A one-shot conversation with `daemon` on its link: `Hello`, then `request` once the `Welcome`
/// is in (when there is one), until `answer` takes a message. A `Refused` or a `StreamEnded` ends
/// it with an error; so does the link going away. The conversation ends when this returns.
pub(crate) async fn converse<T>(
    shared: &Arc<Shared>,
    daemon: &WireDaemonId,
    mut request: Option<ClientMsg>,
    mut answer: impl FnMut(DaemonMsg) -> Option<T>,
) -> Result<T, MissingReason> {
    let mut conversation = Conversation::open(shared, daemon)?;
    loop {
        let msg = conversation.recv().await?;
        if matches!(msg, DaemonMsg::Welcome { .. }) {
            if let Some(request) = request.take() {
                conversation.send(&request)?;
                continue;
            }
        }
        if let Some(found) = answer(msg) {
            return Ok(found);
        }
    }
}

/// A conversation of the orchestrator's own with one daemon on its link (#1726, #2061): `Hello`
/// is sent on opening; it ends when dropped.
pub(crate) struct Conversation {
    shared: Arc<Shared>,
    client: ClientId,
    key: ClientKey,
    link_conn: u64,
    seq: u64,
    answers: mpsc::Receiver<Bytes>,
    /// The catalog and settings of the last `Welcome` read, for the orchestrator's own GitHub
    /// reads (#2126, FR-018).
    welcomed: Option<(CatalogSnapshot, DaemonSettings)>,
    /// The build named in its `Hello`, for [`Self::reopen`].
    build: String,
    /// The hub ended its route because it read too slowly (`slow-consumer`).
    too_slow: bool,
    /// Whether [`Self::recv`] returns a Claude state report instead of only keeping it.
    surface_claude: bool,
    /// Whether [`Self::recv`] returns a memory report, as the barrier of a Claude refresh.
    surface_memory: bool,
}

impl Conversation {
    /// A conversation with `daemon`, its `Hello` sent; `Offline` when the daemon has no link.
    pub(crate) fn open(shared: &Arc<Shared>, daemon: &WireDaemonId) -> Result<Self, MissingReason> {
        Self::open_as(shared, daemon, "orchestrator-list")
    }

    /// As [`Self::open`], naming the build the daemon sees in its `Hello`.
    pub(crate) fn open_as(
        shared: &Arc<Shared>,
        daemon: &WireDaemonId,
        build: &str,
    ) -> Result<Self, MissingReason> {
        let (writer, answers) = mpsc::channel::<Bytes>(WRITER_QUEUE);
        let client = shared.hub().register_client(writer);
        let key = ClientKey {
            client,
            daemon: daemon.clone(),
            conn: ConnectionId(0),
        };
        let mut conversation = Self {
            shared: Arc::clone(shared),
            client,
            key,
            link_conn: 0,
            seq: 0,
            answers,
            welcomed: None,
            build: build.to_owned(),
            too_slow: false,
            surface_claude: false,
            surface_memory: false,
        };
        conversation.link_conn = match shared.hub().open_route(&conversation.key, false) {
            Some(Opened::Route { link_conn }) => link_conn,
            _ => return Err(MissingReason::Offline),
        };
        conversation.send(&hello(build))?;
        Ok(conversation)
    }

    /// The daemon it is with.
    pub(crate) fn daemon(&self) -> &WireDaemonId {
        &self.key.daemon
    }

    /// A new conversation with the same daemon, under the same build name, its `Hello` sent.
    pub(crate) fn reopen(&self) -> Result<Self, MissingReason> {
        Self::open_as(&self.shared, &self.key.daemon, &self.build)
    }

    /// Whether the hub ended this conversation as `slow-consumer`: it fell behind what the daemon
    /// sent, and what followed was dropped (#2192).
    pub(crate) fn too_slow(&self) -> bool {
        self.too_slow
    }

    /// Send `msg` to the daemon.
    pub(crate) fn send(&mut self, msg: &ClientMsg) -> Result<(), MissingReason> {
        self.seq += 1;
        let body = control_payload(msg).map_err(|e| MissingReason::Error(e.to_string()))?;
        let header = RoutedHeader {
            target: None,
            conn: ConnectionId(self.link_conn),
            seq: Sequence(self.seq),
            req: None,
        };
        self.shared.hub().to_daemon(
            &self.key,
            self.link_conn,
            Bytes::from(encode_opaque_payload(&header, &body)),
        );
        Ok(())
    }

    /// The daemon's next message. A `Refused` or a `StreamEnded` is an error; so is the link
    /// going away.
    pub(crate) async fn recv(&mut self) -> Result<DaemonMsg, MissingReason> {
        while let Some(payload) = self.answers.recv().await {
            let Ok(routed) = decode_routed_payload(&payload) else {
                continue;
            };
            let RoutedBody::Opaque(inner) = routed.body else {
                continue;
            };
            let Some(Ok(msg)) = control_body(inner).map(serde_json::from_slice::<DaemonMsg>) else {
                continue;
            };
            return match msg {
                DaemonMsg::Refused { reason } => {
                    Err(MissingReason::Error(format!("refused: {reason:?}")))
                }
                DaemonMsg::StreamEnded { reason } => {
                    self.too_slow = reason == StreamEndReason::SlowConsumer;
                    Err(MissingReason::Error(format!("ended: {reason:?}")))
                }
                // The daemon's one-time upgrade notice (#2175, FR-046): keep the names for the
                // owner, once per daemon, and tell the daemon so it stops sending them.
                DaemonMsg::EnvNotice { names } => {
                    // Acknowledged only once kept: a notice the store could not take stays
                    // pending on the daemon and comes again with the next conversation (FR-046).
                    let shared = Arc::clone(&self.shared);
                    let daemon = self.key.daemon.as_str().to_owned();
                    let kept =
                        tokio::task::spawn_blocking(move || shared.note_env_notice(&daemon, names))
                            .await;
                    match kept {
                        Ok(Ok(())) => self.send(&ClientMsg::EnvNoticeAck)?,
                        Ok(Err(e)) => {
                            tracing::warn!(error = %e, "an environment notice could not be kept");
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "an environment notice could not be kept");
                        }
                    }
                    continue;
                }
                // The daemon's memory state (#2383, FR-012): kept for the daemon details.
                DaemonMsg::Memory { snapshot } => {
                    self.shared
                        .note_memory(self.key.daemon.as_str(), snapshot.clone());
                    if self.surface_memory {
                        return Ok(DaemonMsg::Memory { snapshot });
                    }
                    continue;
                }
                // The daemon's Claude sign-in state (#1952): kept for the daemon details; returned
                // only to a caller that asked for a check.
                DaemonMsg::ClaudeState { report } => {
                    self.shared
                        .note_claude_state(self.key.daemon.as_str(), report.clone());
                    if self.surface_claude {
                        return Ok(DaemonMsg::ClaudeState { report });
                    }
                    continue;
                }
                other => Ok(other),
            };
        }
        Err(MissingReason::Offline)
    }

    /// Store the project identities of a catalogue just read, so the daemon can be named for its
    /// projects while it is offline (#1727).
    fn refresh_identities(&self, catalog: &CatalogSnapshot) {
        // A coordinator's state area is no project of the registry (#2460 FR-018).
        let identities = catalog
            .projects
            .iter()
            .filter(|p| p.area.is_none())
            .map(|p| p.identity.clone());
        self.shared.update(|registry| {
            (
                (),
                registry.set_project_identities(&self.key.daemon, identities),
            )
        });
    }

    /// Ask the daemon for a Claude sign-in check now and read the report that answers it (#1952).
    ///
    /// The daemon may send a report on connect, ahead of any answer. A memory request is a
    /// barrier: the daemon answers it after everything it queued on connect, so a report that
    /// arrives before its answer is the connect one and is dropped. No clock is compared, since
    /// the daemon's and the orchestrator's can differ.
    pub(crate) async fn refresh_claude_state(
        &mut self,
    ) -> Result<micold_core::sessions::claude_state::ClaudeStateReport, MissingReason> {
        self.welcome().await?;
        self.surface_memory = true;
        self.send(&ClientMsg::MemoryRequest)?;
        while !matches!(self.recv().await?, DaemonMsg::Memory { .. }) {}
        self.surface_memory = false;
        self.surface_claude = true;
        self.send(&ClientMsg::ClaudeStateRefresh)?;
        loop {
            if let DaemonMsg::ClaudeState { report } = self.recv().await? {
                return Ok(report);
            }
        }
    }

    /// The catalogue the daemon's `Welcome` carries; the first thing to read after opening.
    pub(crate) async fn welcome(&mut self) -> Result<CatalogSnapshot, MissingReason> {
        self.welcome_keeping(|_| {}).await
    }

    /// The settings the daemon's `Welcome` carries (#2061 M5c).
    pub(crate) async fn welcome_settings(&mut self) -> Result<DaemonSettings, MissingReason> {
        loop {
            if let DaemonMsg::Welcome { settings, .. } = self.recv().await? {
                return Ok(settings);
            }
        }
    }

    /// The plan usage and the settings the daemon's `Welcome` carries (#2061 M6c2).
    pub(crate) async fn welcome_plan_usage(
        &mut self,
    ) -> Result<(Option<UsageReading>, DaemonSettings), MissingReason> {
        loop {
            if let DaemonMsg::Welcome {
                settings,
                plan_usage,
                ..
            } = self.recv().await?
            {
                return Ok((plan_usage, settings));
            }
        }
    }

    /// The catalog and settings of the last `Welcome` read on this conversation.
    pub(crate) fn welcomed(&self) -> Option<&(CatalogSnapshot, DaemonSettings)> {
        self.welcomed.as_ref()
    }

    /// As [`Self::welcome`], each message before it given to `keep` (the pending prompts the
    /// daemon replays to a new client, #2061 M3c).
    pub(crate) async fn welcome_keeping(
        &mut self,
        mut keep: impl FnMut(DaemonMsg),
    ) -> Result<CatalogSnapshot, MissingReason> {
        loop {
            match self.recv().await? {
                DaemonMsg::Welcome {
                    catalog, settings, ..
                } => {
                    self.refresh_identities(&catalog);
                    self.welcomed = Some((catalog.clone(), settings));
                    return Ok(catalog);
                }
                other => keep(other),
            }
        }
    }
}

impl Drop for Conversation {
    fn drop(&mut self) {
        self.shared.hub().client_gone(self.client);
    }
}

/// The `kind` rows of a daemon's catalogue.
fn rows_of(kind: ListKind, catalog: CatalogSnapshot, areas: Areas) -> ListRows {
    // A coordinator's state area is no project the user lists (#2460 FR-018).
    let projects: Vec<_> = catalog
        .projects
        .into_iter()
        .filter(|p| areas == Areas::Keep || p.area.is_none())
        .collect();
    match kind {
        ListKind::Projects => ListRows::Projects(projects),
        ListKind::Worktrees => {
            ListRows::Worktrees(projects.into_iter().flat_map(|p| p.worktrees).collect())
        }
        ListKind::Sessions => {
            ListRows::Sessions(projects.into_iter().flat_map(|p| p.sessions).collect())
        }
    }
}

#[cfg(test)]
mod hosts_tests {
    use super::*;

    /// #2778 D18, #2460 FR-018: the client snapshot keeps a coordinator's state area and its
    /// session; every other list drops it.
    #[test]
    fn only_the_snapshot_keeps_a_state_area() {
        use micold_core::platform::protocol::messages::ProjectSnapshot;
        use micold_core::workspaces::project::CoordinatorAreaTag;
        let catalog = || {
            let mut user = ProjectSnapshot {
                daemon: WireDaemonId::local(),
                identity: Default::default(),
                path: "/repo".into(),
                display_name: "repo".into(),
                is_git_repo: true,
                available: true,
                worktrees: vec![],
                sessions: vec![],
                github_repo: None,
                clone: None,
                area: None,
            };
            let mut area = user.clone();
            area.path = "/areas/c1".into();
            area.area = Some(CoordinatorAreaTag {
                coordinator: "c1".into(),
                name: "Ops".into(),
            });
            user.display_name = "user".into();
            CatalogSnapshot {
                projects: vec![user, area],
                ..Default::default()
            }
        };
        let names = |rows: ListRows| match rows {
            ListRows::Projects(p) => p.into_iter().map(|p| p.path).collect::<Vec<_>>(),
            _ => panic!("projects expected"),
        };
        assert_eq!(
            names(rows_of(ListKind::Projects, catalog(), Areas::Keep)).len(),
            2
        );
        assert_eq!(
            names(rows_of(ListKind::Projects, catalog(), Areas::Drop)),
            vec![std::path::PathBuf::from("/repo")]
        );
    }

    /// Review A2 M3 F1: a replace or a stop (#1957, FR-007a) must see an interrupted-resumable,
    /// failed or idle session too; only the coordinator watch (FR-009) keeps the live ones.
    #[test]
    fn a_replace_probe_sees_every_session_and_the_watch_only_live_ones() {
        let sessions = || {
            vec![
                ("run".to_owned(), WireLifecycle::Running),
                ("paused".to_owned(), WireLifecycle::InterruptedResumable),
                ("idle".to_owned(), WireLifecycle::Idle),
            ]
        };
        assert_eq!(
            ids_of(sessions(), Probed::Every),
            vec!["run", "paused", "idle"]
        );
        assert_eq!(ids_of(sessions(), Probed::Live), vec!["run"]);
    }

    #[test]
    fn only_a_running_or_starting_session_is_hosted() {
        let failed = WireLifecycle::Failed {
            reason: "exited".into(),
            attempts: 3,
        };
        for ended in [
            WireLifecycle::Idle,
            failed,
            WireLifecycle::InterruptedResumable,
        ] {
            assert!(!hosts(&ended), "{ended:?}");
        }
        for live in [
            WireLifecycle::Starting,
            WireLifecycle::Running,
            WireLifecycle::Restarting { attempts: 1 },
            WireLifecycle::WaitingForMemory,
        ] {
            assert!(hosts(&live), "{live:?}");
        }
    }

    /// #2999 (P4.2): what only an older daemon still sends is skipped, and the conversation goes on.
    #[tokio::test]
    async fn a_notice_only_an_older_daemon_sends_is_skipped() {
        let (shared, _dir) = crate::sessions::terminal::tests::shared();
        let daemon: WireDaemonId = "old".parse().unwrap();
        let (link, _to_daemon) = mpsc::channel(WRITER_QUEUE);
        shared.hub().register_link(&daemon, link);
        let mut conversation = Conversation::open(&shared, &daemon).expect("the daemon is linked");
        for (seq, sent) in [
            r#"{"SettingsChanged":{"settings":{"a_setting_nobody_knows":1}}}"#,
            r#"{"AttentionGranted":{"session":"00000000-0000-0000-0000-000000000001","seq":3,"kind":"TurnFinished"}}"#,
            r#"{"SessionErrorNotice":{"session":"00000000-0000-0000-0000-000000000001","kind":"UsageLimit","text":"limit"}}"#,
            r#"{"Pong":{"nonce":7}}"#,
        ]
        .into_iter()
        .enumerate()
        {
            let value: serde_json::Value = serde_json::from_str(sent).unwrap();
            let inner = control_payload(&value).unwrap();
            shared.hub().from_daemon(
                &daemon,
                conversation.link_conn,
                seq as u64 + 1,
                None,
                &inner,
            );
        }
        let known = async {
            while conversation.recv().await.expect("the conversation goes on")
                != (DaemonMsg::Pong { nonce: 7 })
            {}
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), known)
            .await
            .expect("the known message is read");
    }
}
