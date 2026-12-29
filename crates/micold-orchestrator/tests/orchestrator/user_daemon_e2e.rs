//! #3074 end to end (T009, FR-025, story 1): a real orchestrator with empty storage, over the `crd`
//! backend, and a real daemon for the instance it makes. Nobody sends a request about a daemon.

use micold_core::fleet::upkeep::FIRST_TRY_SECS;

use super::*;

impl Stand {
    /// An orchestrator with empty storage that makes the user's daemon, whose pods do `play`.
    async fn empty(play: Play) -> Self {
        crate::structured::fake_stream_cli();
        no_github();
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let socket = dir.path().join("orchestrator.sock");
        let listener =
            PlayedListener::start(socket, Duration::from_millis(200), UNSAVED_WAIT).await;
        listener.seed("acme/a", "await-stdin\n");
        listener.play(play);
        let templates = Arc::new(FakeTemplates::new());
        templates.put(TEMPLATE, template(4));
        let user_daemon = settings_for(&template(4), InstanceRole::Coordinator);
        let user_daemon = KindSettings::Kubernetes(user_daemon);
        Self::on_with(dir, listener, templates, Some(user_daemon)).await
    }

    /// The only provisioned daemon, once `want` holds of it.
    async fn users(&self, want: impl Fn(&ProvisionedRow) -> bool) -> ProvisionedRow {
        let only = async || {
            let rows = self.service.rows().await.unwrap();
            assert!(rows.len() <= 1, "{rows:?}");
            let id = &rows.first()?.id;
            self.service.row(id).await.unwrap()
        };
        within("the user's daemon", async {
            loop {
                match only().await {
                    Some(row) if want(&row) => return row,
                    _ => tokio::time::sleep(LOOK).await,
                }
            }
        })
        .await
    }
}

/// What `stand` lists for a client.
async fn shown(ws: &mut crate::ws_support::Ws, id: u64) -> Value {
    let answer = ws.ask(json!({"id": id, "type": "subscribe"})).await;
    answer["snapshot"].clone()
}

/// Story 1 scenarios 1 and 2: on a fresh install a daemon links by itself, and a project and a
/// session are the first things a person does.
#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_install_has_a_daemon_for_the_first_project_and_session() {
    let stand = Stand::empty(Play::Run).await;
    let row = stand
        .users(|row| row.state.kind() == StateKind::Running)
        .await;
    assert!(online(&stand, &row.id).await);

    let mut ws = stand.api.client().await;
    let url = "https://github.com/acme/a.git";
    let added = ws
        .ask(json!({"id": 1, "type": "add_project", "daemon": row.id, "url": url}))
        .await;
    assert_ne!(added["type"], "error", "{added}");
    let project = within("its clone is listed", async {
        for id in 100.. {
            let shown = shown(&mut ws, id).await;
            if let Some(project) = shown["projects"][0]["id"].as_str() {
                return project.to_owned();
            }
            tokio::time::sleep(LOOK * 5).await;
        }
        unreachable!()
    })
    .await;
    let started = within("the clone is ready", async {
        for id in 500.. {
            let started = ws
                .ask(
                    json!({"id": id, "type": "create_session", "daemon": row.id, "project": project,
                    "location": format!("{project}#"), "kind": {"provider": "claude_code"},
                    "structured": true}),
                )
                .await;
            if started["reason"] != "not_ready" {
                return started;
            }
            tokio::time::sleep(LOOK * 5).await;
        }
        unreachable!()
    })
    .await;
    assert_eq!(started["type"], "session_created", "{started}");
    stand.users(|_| true).await;
}

/// Story 1 scenario 15, FR-027: the first start enrolls the daemon and is lost. A later one brings the
/// same daemon up on the volume of the first.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_start_lost_after_the_enrollment_is_made_good_on_its_volume() {
    let crash = waits(Reason::CrashLoop);
    let stand = Stand::empty(Play::Enroll(crash.into())).await;
    let failed = stand
        .users(|row| row.state.kind() == StateKind::Failed)
        .await;
    let home = stand.listener.home(&failed.id).unwrap();
    std::fs::write(home.join("identity"), "of the first start").unwrap();
    let mut ws = stand.api.client().await;
    let failure = shown(&mut ws, 1).await["provisioned"][0]["failure"].clone();
    assert!(
        failure["cause"].is_string(),
        "a client can say why: {failure}"
    );

    // The cause is gone before the next try, which the pause and the first minute put off.
    stand.listener.play(Play::Run);
    let clock = &stand.api.orchestrator.clock;
    clock.advance(Duration::from_secs(FIRST_TRY_SECS + 1));
    stand.users(|row| row.attempt >= 2).await;
    stand.listener.revive(&failed.id).await;
    let row = stand
        .users(|row| row.state.kind() == StateKind::Running)
        .await;
    assert_eq!(row.id, failed.id);
    assert!(online(&stand, &row.id).await);
    assert_eq!(stand.listener.home(&row.id), Some(home.clone()));
    assert!(home.join("identity").exists(), "its volume stays");
    assert_eq!(stand.listener.instances.creates(), 1);
}
