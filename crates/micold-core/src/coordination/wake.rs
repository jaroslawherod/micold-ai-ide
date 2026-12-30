//! When a message wakes its coordinator (#3230): the class of each message for a coordinator's inbox.
//! The classes are defined here alone, for every sender (FR-002).

use serde_json::Value;

use super::message::{MessageKind, NewMessage};

/// How old a [`WakeClass::Grouped`] event gets before it wakes its coordinator, in seconds.
pub const GROUPED_SECS: i64 = 60;
/// How old a [`WakeClass::Quiet`] event gets before it wakes its coordinator, in seconds.
pub const QUIET_SECS: i64 = 30 * 60;

/// When a message wakes the coordinator that has not read it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WakeClass {
    /// Somebody waits for the coordinator: at once.
    Now,
    /// The coordinator has something to do or to decide: after [`GROUPED_SECS`], with what came
    /// meanwhile.
    Grouped,
    /// The coordinator has nothing to do: after [`QUIET_SECS`].
    Quiet,
}

macro_rules! coordinator_events {
    ($($(#[$doc:meta])* $variant:ident => $text:literal,)+) => {
        /// A runtime event for a coordinator's inbox. A new type gets a variant, and with it a class.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum CoordinatorEvent {
            $($(#[$doc])* $variant,)+
        }

        impl CoordinatorEvent {
            /// Every type.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The stored text.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            /// The type `text` names.
            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

coordinator_events! {
    /// A worker's turn ended with a question that it did not ask with the tool.
    WorkerQuestion => "worker_question",
    /// A worker waits at a prompt of its session.
    WorkerWaiting => "worker_waiting",
    /// A worker ended its turn with its item unfinished.
    WorkerIdle => "worker_idle",
    /// A worker's turn was cut off.
    WorkerInterrupted => "worker_interrupted",
    /// A worker found its task not ready to be worked on.
    NotReady => "not_ready",
    /// An answer did not reach its worker.
    AnswerUndelivered => "answer_undelivered",
    /// The restarts of a worker did not help.
    Escalated => "escalated",
    /// A worker is gone for good.
    WorkerLost => "worker_lost",
    /// There is room for waiting tasks.
    CapacityFree => "capacity_free",
    /// A worker did nothing for a long time.
    Stuck => "stuck",
    /// A worker's context is nearly full.
    ContextFull => "context_full",
    /// An item cannot go on.
    ItemBlocked => "item_blocked",
    /// The checks of a pull request failed.
    CiFailed => "ci_failed",
    /// A review asks for changes.
    ReviewChanges => "review_changes",
    /// A pull request was merged.
    PrMerged => "pr_merged",
    /// A pull request was closed without a merge.
    PrClosed => "pr_closed",
    /// A pull request cannot be read.
    PrUnreadable => "pr_unreadable",
    /// A pull request has no checks.
    NoChecks => "no_checks",
    /// A pull request waits for its review.
    ReviewWaiting => "review_waiting",
    /// The user decided about an item.
    ItemDecided => "item_decided",
    /// A pull request was merged without the approval it needs.
    MergedWithoutApproval => "merged_without_approval",
    /// The runtime's question about failed checks was closed.
    BounceQuestionClosed => "bounce_question_closed",
    /// A task is still on hold.
    StillOnHold => "still_on_hold",
    /// The issue of a finished task is still open.
    IssueLeftOpen => "issue_left_open",
    /// A hand-off was given up.
    HandOffGivenUp => "hand_off_given_up",
    /// A task could not be started by itself.
    AutoStartFailed => "auto_start_failed",
    /// A worker could not be started.
    WorkerStartFailed => "worker_start_failed",
    /// A worker stopped with an error.
    WorkerFailed => "worker_failed",
    /// The start script of a worker failed.
    WorkerScriptFailed => "worker_script_failed",
    /// The files of a worker were kept.
    WorkerKept => "worker_kept",
    /// A worker cannot be reached.
    WorkerUnreachable => "worker_unreachable",
    /// A worker waits for room to come back.
    WorkerWaitingForRoom => "worker_waiting_for_room",
    /// The user answered a proposal for a worker setting.
    WorkerProposalAnswered => "worker_proposal_answered",
    /// A worker can be reached again, or runs again.
    WorkerBack => "worker_back",
    /// There is no room for a worker.
    WorkerNoRoom => "worker_no_room",
    /// A worker started.
    WorkerStarted => "worker_started",
    /// A worker that is not needed now was put away.
    WorkerPutAway => "worker_put_away",
    /// A session compacted its conversation.
    Compacted => "compacted",
    /// A task was started by itself.
    AutoStarted => "auto_started",
    /// An item can go on.
    ItemUnblocked => "item_unblocked",
    /// A task was put on hold.
    TaskOnHold => "task_on_hold",
    /// A task on hold was resumed.
    TaskResumed => "task_resumed",
    /// A task runs before all others.
    TaskFirst => "task_first",
    /// A task no longer runs before all others.
    TaskFirstRemoved => "task_first_removed",
    /// The user's go-ahead ended.
    GoAheadEnded => "go_ahead_ended",
}

impl CoordinatorEvent {
    /// The class of this type with the JSON `body`. There is no wildcard: a new type does not build
    /// without a class.
    pub fn class(self, body: &str) -> WakeClass {
        match self {
            Self::WorkerQuestion
            | Self::WorkerWaiting
            | Self::WorkerIdle
            | Self::WorkerInterrupted
            | Self::NotReady
            | Self::AnswerUndelivered
            | Self::Escalated
            | Self::WorkerLost => WakeClass::Now,
            Self::CapacityFree
            | Self::Stuck
            | Self::ContextFull
            | Self::ItemBlocked
            | Self::CiFailed
            | Self::ReviewChanges
            | Self::PrMerged
            | Self::PrClosed
            | Self::PrUnreadable
            | Self::NoChecks
            | Self::ReviewWaiting
            | Self::ItemDecided
            | Self::MergedWithoutApproval
            | Self::BounceQuestionClosed
            | Self::StillOnHold
            | Self::IssueLeftOpen
            | Self::HandOffGivenUp
            | Self::AutoStartFailed
            | Self::WorkerStartFailed
            | Self::WorkerFailed
            | Self::WorkerScriptFailed
            | Self::WorkerKept
            | Self::WorkerUnreachable
            | Self::WorkerWaitingForRoom
            | Self::WorkerProposalAnswered => WakeClass::Grouped,
            Self::WorkerBack => quiet_when(body, resumed),
            Self::WorkerNoRoom => quiet_when(body, |b| !b["task"].is_null()),
            Self::WorkerStarted
            | Self::WorkerPutAway
            | Self::Compacted
            | Self::AutoStarted
            | Self::ItemUnblocked
            | Self::TaskOnHold
            | Self::TaskResumed
            | Self::TaskFirst
            | Self::TaskFirstRemoved
            | Self::GoAheadEnded => WakeClass::Quiet,
        }
    }
}

/// *Quiet* when `body` can be read and `goes_on` says so of it, else *grouped*.
fn quiet_when(body: &str, goes_on: impl Fn(&Value) -> bool) -> WakeClass {
    let body = serde_json::from_str::<Value>(body).ok();
    match body.filter(Value::is_object) {
        Some(body) if goes_on(&body) => WakeClass::Quiet,
        _ => WakeClass::Grouped,
    }
}

/// Whether the session of a worker that is back resumed. A body without the field was stored before
/// there was one, and says it in words.
fn resumed(body: &Value) -> bool {
    body["resumed"].as_bool().unwrap_or_else(|| {
        let next = body["next"].as_str().unwrap_or_default();
        !next.starts_with("its session did not resume")
    })
}

/// The class of `message`, one for a coordinator's inbox (FR-001).
pub fn class_of(message: &NewMessage) -> WakeClass {
    match message.kind {
        MessageKind::Question | MessageKind::Done | MessageKind::Answer => WakeClass::Now,
        MessageKind::Event => message
            .event_type
            .as_deref()
            .and_then(CoordinatorEvent::parse)
            .map_or(WakeClass::Now, |event| event.class(&message.body)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: MessageKind, event_type: Option<&str>, body: &str) -> NewMessage {
        NewMessage {
            coordinator: "c1".into(),
            kind,
            from_session: "runtime".into(),
            to_session: None,
            unit: None,
            request_id: "r".into(),
            reply_to: None,
            subject: "s".into(),
            body: body.into(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: event_type.map(str::to_owned),
        }
    }

    fn class_of_event(event_type: &str, body: &str) -> WakeClass {
        class_of(&message(MessageKind::Event, Some(event_type), body))
    }

    const NOW: &[&str] = &[
        "worker_question",
        "worker_waiting",
        "worker_idle",
        "worker_interrupted",
        "not_ready",
        "answer_undelivered",
        "escalated",
        "worker_lost",
    ];
    const GROUPED: &[&str] = &[
        "capacity_free",
        "stuck",
        "context_full",
        "item_blocked",
        "ci_failed",
        "review_changes",
        "pr_merged",
        "pr_closed",
        "pr_unreadable",
        "no_checks",
        "review_waiting",
        "item_decided",
        "merged_without_approval",
        "bounce_question_closed",
        "still_on_hold",
        "issue_left_open",
        "hand_off_given_up",
        "auto_start_failed",
        "worker_start_failed",
        "worker_failed",
        "worker_script_failed",
        "worker_kept",
        "worker_unreachable",
        "worker_waiting_for_room",
        "worker_proposal_answered",
    ];
    const QUIET: &[&str] = &[
        "worker_started",
        "worker_put_away",
        "compacted",
        "auto_started",
        "item_unblocked",
        "task_on_hold",
        "task_resumed",
        "task_first",
        "task_first_removed",
        "go_ahead_ended",
    ];

    #[test]
    fn each_event_has_the_class_the_spec_gives_it() {
        let classes = [
            (NOW, WakeClass::Now),
            (GROUPED, WakeClass::Grouped),
            (QUIET, WakeClass::Quiet),
        ];
        for (types, class) in classes {
            for event_type in types {
                assert_eq!(class_of_event(event_type, "{}"), class, "{event_type}");
                assert!(
                    CoordinatorEvent::parse(event_type).is_some(),
                    "{event_type}"
                );
            }
        }
        let by_body = ["worker_back", "worker_no_room"];
        let named = NOW.len() + GROUPED.len() + QUIET.len() + by_body.len();
        assert_eq!(CoordinatorEvent::ALL.len(), named);
    }

    #[test]
    fn a_worker_that_is_back_needs_its_coordinator_only_when_its_session_did_not_resume() {
        for (body, class) in [
            (r#"{"resumed":true,"next":"n"}"#, WakeClass::Quiet),
            (r#"{"resumed":false,"next":"n"}"#, WakeClass::Grouped),
            // Stored before the field existed.
            (
                r#"{"next":"its session did not resume: start it"}"#,
                WakeClass::Grouped,
            ),
            (r#"{"next":"its conversation goes on"}"#, WakeClass::Quiet),
            (r#"{"next":"its conv"#, WakeClass::Grouped),
            ("[]", WakeClass::Grouped),
        ] {
            assert_eq!(class_of_event("worker_back", body), class, "{body}");
        }
    }

    #[test]
    fn a_worker_without_room_needs_its_coordinator_only_when_it_has_no_task() {
        for (body, class) in [
            (r#"{"task":"t1"}"#, WakeClass::Quiet),
            (r#"{"task":null}"#, WakeClass::Grouped),
            ("no json", WakeClass::Grouped),
        ] {
            assert_eq!(class_of_event("worker_no_room", body), class, "{body}");
        }
    }

    #[test]
    fn who_waits_for_an_answer_and_what_nobody_classed_are_told_at_once() {
        for kind in [
            MessageKind::Question,
            MessageKind::Done,
            MessageKind::Answer,
        ] {
            assert_eq!(class_of(&message(kind, None, "b")), WakeClass::Now);
        }
        // The runtime's own question carries a type.
        let bounce = message(MessageKind::Question, Some("bounce_limit"), "b");
        assert_eq!(class_of(&bounce), WakeClass::Now);
        assert_eq!(class_of_event("from_a_later_version", "{}"), WakeClass::Now);
        let untyped = message(MessageKind::Event, None, "b");
        assert_eq!(class_of(&untyped), WakeClass::Now);
    }

    #[test]
    fn stored_texts_round_trip() {
        for event in CoordinatorEvent::ALL {
            assert_eq!(CoordinatorEvent::parse(event.as_str()), Some(*event));
        }
        assert_eq!(CoordinatorEvent::parse("parent_input"), None);
    }
}
