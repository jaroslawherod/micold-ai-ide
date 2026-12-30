//! #3230 end to end: when a line is typed into a coordinator's session. A real orchestrator, a real
//! daemon over its link and a stand-in `claude` that records every line. No test waits for a minute or
//! for half an hour: it moves the time at which a message was stored back.

use micold_core::coordination::message::{MessageKind, NewMessage, RUNTIME_SENDER};
use micold_core::coordination::wake::CoordinatorEvent;

use super::*;

/// Long enough for two looks at the coordinators.
const LOOKS: Duration = Duration::from_secs(5);

/// What was stored until now, was stored a second more than half an hour earlier.
pub(super) const HALF_AN_HOUR_AGO: &str = "UPDATE messages SET created_at = created_at - 1801";

impl Stand {
    /// The coordinator of `office` in no turn, with an empty inbox: how many lines tell it to read.
    async fn at_rest(&self, office: &Office) -> impl Fn() -> usize {
        let typed = self.typed_to(office);
        let areas = self.listener.home(&office.daemon).unwrap();
        let area = areas
            .join("data/coordinator-areas")
            .join(&office.coordinator)
            .join(".claude/worktrees/state");
        crate::ws_stateless_restart::leave_conversation(&area, office.session.parse().unwrap());
        self.dies_and_returns(office).await;
        self.all_read().await;
        tokio::time::sleep(LOOKS).await;
        typed
    }

    /// The pod of the coordinator of `office` dies and is made again, and its session goes on.
    async fn dies_and_returns(&self, office: &Office) {
        self.listener.kill(&office.daemon);
        self.goes_offline(&office.daemon).await;
        self.listener.revive(&office.daemon).await;
        self.settle().await;
    }

    /// `event` happens `seconds` ago, `count` times.
    async fn happens(&self, office: &Office, event: CoordinatorEvent, count: usize, seconds: i64) {
        let (coordinator, at) = (office.coordinator.clone(), self.now() - seconds);
        read(self.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            let before = store.list(&coordinator).unwrap().len();
            for n in before..before + count {
                let message = of_runtime(coordinator.clone(), event, format!("event-{n}"));
                store.insert(message, at).unwrap();
            }
        })
        .await;
    }

    /// `event` is stored now under `request_id` for the coordinator of `office`.
    async fn stores(&self, office: &Office, event: CoordinatorEvent, request_id: &str) {
        let (coordinator, at) = (office.coordinator.clone(), self.now());
        let request_id = request_id.to_owned();
        read(self.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            let message = of_runtime(coordinator, event, request_id);
            store.insert(message, at).unwrap();
        })
        .await;
    }

    /// How many events the coordinator of `office` reads, and it acknowledges them if `acks`.
    async fn reads(&self, office: &Office, acks: bool) -> usize {
        let read = self.call(office, "read_inbox", json!({})).await.unwrap();
        let events = read["events"].as_array().unwrap();
        if acks {
            let ids: Vec<&Value> = events.iter().map(|e| &e["id"]).collect();
            let ack = json!({ "ack": ids });
            self.call(office, "read_inbox", ack).await.unwrap();
        }
        events.len()
    }
}

/// An event of the runtime for `coordinator`.
fn of_runtime(coordinator: String, event: CoordinatorEvent, request_id: String) -> NewMessage {
    NewMessage {
        coordinator,
        kind: MessageKind::Event,
        from_session: RUNTIME_SENDER.to_owned(),
        to_session: None,
        unit: None,
        request_id,
        reply_to: None,
        subject: event.as_str().to_owned(),
        body: "{}".to_owned(),
        options: vec![],
        outcome: None,
        prs: vec![],
        event_type: Some(event.as_str().to_owned()),
    }
}

/// `typed` gives `count`, and no look makes it more.
async fn stays(typed: &impl Fn() -> usize, count: usize) {
    until("the line is typed", async || typed() >= count).await;
    tokio::time::sleep(LOOKS).await;
    assert_eq!(typed(), count);
}

/// US1.1, US1.2, SC-001: the clock stands still, so what is typed waited for nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_and_a_done_are_typed_at_once() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let typed = stand.at_rest(&office).await;
    let before = typed();
    let ask = json!({"subject": "Which port?", "request_id": "q1"});
    stand
        .worker_says(&row, "ask_coordinator", ask)
        .await
        .unwrap();
    stays(&typed, before + 1).await;
    let answer = json!({"request_id": "q1", "text": "Port 80."});
    stand
        .call(&office, "answer_question", answer)
        .await
        .unwrap();
    stand.all_read().await;

    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    stand.worker_says(&row, "report_done", done).await.unwrap();
    until("the done is typed", async || typed() > before + 1).await;
}

/// US2.1, US2.2, SC-002, SC-003: grouped events that go on arriving are one line a minute, which comes
/// a minute after the oldest, and the coordinator reads all of them in it.
#[tokio::test(flavor = "multi_thread")]
async fn grouped_events_are_one_line_a_minute() {
    let (stand, office) = Stand::with_office().await;
    let typed = stand.at_rest(&office).await;
    let before = typed();
    for minute in 1..=3 {
        for ago in (0..=54).rev().step_by(6) {
            let event = CoordinatorEvent::CiFailed;
            stand.happens(&office, event, 1, ago).await;
        }
        stays(&typed, before + minute - 1).await;
        stand.sql(A_MINUTE_AGO).await;
        stays(&typed, before + minute).await;
        assert_eq!(stand.reads(&office, true).await, 10);
    }
}

/// US3.1, US3.2, US3.4, SC-004: quiet events alone type nothing for half an hour and one line after,
/// and one that was read types nothing at all.
#[tokio::test(flavor = "multi_thread")]
async fn quiet_events_alone_are_one_line_after_half_an_hour() {
    let (stand, office) = Stand::with_office().await;
    let typed = stand.at_rest(&office).await;
    let before = typed();
    for event in [
        CoordinatorEvent::WorkerStarted,
        CoordinatorEvent::WorkerPutAway,
        CoordinatorEvent::Compacted,
    ] {
        stand.happens(&office, event, 1, 1_790).await;
    }
    stays(&typed, before).await;
    stand.sql(A_MINUTE_AGO).await;
    stays(&typed, before + 1).await;
    assert_eq!(stand.reads(&office, true).await, 3);

    let event = CoordinatorEvent::Compacted;
    stand.happens(&office, event, 1, 0).await;
    assert_eq!(stand.reads(&office, false).await, 1);
    stand.sql(HALF_AN_HOUR_AGO).await;
    stand.passes(40).await;
    stays(&typed, before + 1).await;
    assert_eq!(stand.reads(&office, true).await, 1, "it stays in the inbox");
}

/// US2.4, US2.5, US3.5, US3.6, FR-011, SC-005: neither a restart of the orchestrator nor one of the
/// coordinator loses what waits, tells of it early or types a line of its own.
#[tokio::test(flavor = "multi_thread")]
async fn what_waits_outlives_both_restarts_and_is_told_once() {
    let (mut stand, office) = Stand::with_office().await;
    let typed = stand.at_rest(&office).await;
    let before = typed();
    for (told, of_orchestrator) in [true, false].into_iter().enumerate() {
        let before = before + told;
        for event in [CoordinatorEvent::CiFailed, CoordinatorEvent::WorkerStarted] {
            stand.happens(&office, event, 1, 0).await;
        }
        if of_orchestrator {
            stand = stand.restart().await;
            stand.settle().await;
        } else {
            stand.dies_and_returns(&office).await;
        }
        stays(&typed, before).await;
        stand.sql(A_MINUTE_AGO).await;
        stays(&typed, before + 1).await;
        assert_eq!(stand.reads(&office, true).await, 2);
    }
}

/// US3.9, FR-009: a quiet event that comes while a line was not acted on has no part in its reminder.
/// It is reminded of itself once its half hour is over, and once.
#[tokio::test(flavor = "multi_thread")]
async fn a_quiet_event_behind_an_unread_line_is_told_after_its_half_hour() {
    let (stand, office) = Stand::with_office().await;
    let typed = stand.at_rest(&office).await;
    let before = typed();
    stand
        .happens(&office, CoordinatorEvent::CiFailed, 1, 61)
        .await;
    stays(&typed, before + 1).await;
    stand
        .happens(&office, CoordinatorEvent::WorkerStarted, 1, 0)
        .await;
    stand.passes(40).await;
    stays(&typed, before + 2).await;
    stand.passes(40).await;
    stays(&typed, before + 2).await;

    stand.sql(HALF_AN_HOUR_AGO).await;
    tokio::time::sleep(LOOKS).await;
    stand.passes(40).await;
    stays(&typed, before + 3).await;
    stand.passes(40).await;
    stays(&typed, before + 3).await;
    assert_eq!(stand.reads(&office, true).await, 2);
}

/// US4.3, US4.4, SC-007: a silent worker that goes on before its coordinator is woken wakes it never.
#[tokio::test(flavor = "multi_thread")]
async fn a_silence_that_is_over_types_nothing() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let typed = stand.at_rest(&office).await;
    let before = typed();
    let unit = row.unit;
    // Silent since the start of time: whatever its session did counts as after.
    stand
        .stores(&office, CoordinatorEvent::Stuck, &format!("{unit}:stuck:0"))
        .await;
    tokio::time::sleep(LOOKS).await;
    stand.sql(A_MINUTE_AGO).await;
    stays(&typed, before).await;
    assert_eq!(stand.reads(&office, true).await, 0);
}

/// US4.6, US4.7, FR-015: an offer that was read types no line when its room goes and comes back, and
/// one when there is one more task to offer.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_that_holds_nothing_new_types_no_line() {
    let (stand, office) = Stand::with_office().await;
    stand.places(2);
    let typed = stand.at_rest(&office).await;
    let before = typed();
    let one = stand.enqueue(&office, "one").await;
    stand.offered(&office, 1, &[&one]).await;
    stand.sql(A_MINUTE_AGO).await;
    stays(&typed, before + 1).await;
    assert_eq!(stand.reads(&office, true).await, 1);

    stand.room_goes_and_comes(&office).await;
    stand.sql(A_MINUTE_AGO).await;
    stays(&typed, before + 1).await;
    assert_eq!(stand.reads(&office, true).await, 0);

    let two = stand.enqueue(&office, "two").await;
    stand.offered(&office, 2, &[&one, &two]).await;
    stand.sql(A_MINUTE_AGO).await;
    stays(&typed, before + 2).await;
}
