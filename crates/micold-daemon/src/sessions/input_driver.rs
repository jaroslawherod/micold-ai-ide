//! The input driver (#941 research R2, data-model *Daemon*): one task that takes the turn ends and
//! output ends structured sessions' stdout readers report and, for each in order, delivers the
//! next queued message when the session is idle and tells every window
//! ([`DaemonState::turn_closed`]). It also takes what became of each message sent now (#3218,
//! [`hand_over_reported`]). A reader never takes the state's lock; this task does.
//!
//! It also writes the interrupts windows ask for and runs one overdue timer per ask (research R4,
//! FR-015): the 10 s are the daemon's, so every window, early or late, sees the same notice.

use std::sync::Arc;

use micold_core::sessions::closing_question::closing_question;
use tokio::sync::mpsc;

use crate::platform::state::{DaemonState, PendingInterrupt};
use crate::sessions::structured::{HandOverReport, Handed, InputReport};

/// Handle every report on `feed`, one at a time and in order, until the service stops. Each step
/// may write to a CLI's stdin, so it runs on a blocking thread.
pub async fn drive(state: Arc<DaemonState>, mut feed: mpsc::UnboundedReceiver<InputReport>) {
    while let Some(report) = feed.recv().await {
        let state = Arc::clone(&state);
        let _ = tokio::task::spawn_blocking(move || {
            let mut closed = match report {
                InputReport::TurnClosed(closed) => closed,
                InputReport::HandOver(report) => return hand_over_reported(&state, report),
            };
            // Masked before it is cut, so that no part of a secret is left (#2901).
            let text = closed.closing_text.take();
            let text = text.map(|text| state.secret_mask().apply(&text).into_owned());
            let question = text.and_then(|text| closing_question(&text));
            state.turn_closed(closed, question);
        })
        .await;
    }
}

/// What a stdout reader reported of the messages sent now (#3218): a received one leaves the input,
/// one that may not have been received waits again, on hold and marked, and the first report of a
/// process lets the others be written during the turn. **Blocking**: it may write to the CLI.
fn hand_over_reported(state: &DaemonState, report: HandOverReport) {
    let HandOverReport {
        session,
        process,
        ended,
        turn_changed,
    } = report;
    state.input_reported(session, process, turn_changed, |input, current| {
        match ended {
            // Also from an earlier process, whose end returned it before this was read.
            Some(Handed::Received(entry)) => {
                input.received(entry);
            }
            Some(Handed::Returned(entry)) if current => input.returned(entry),
            Some(Handed::Returned(_)) | None => {}
        }
    });
}

/// Write `pending`, an interrupt a window asked for ([`DaemonState::ask_interrupt`]), off the async
/// threads, then, when it was written, arm its overdue timer: the ask goes `Overdue` when the bound
/// passes with the same ask still open ([`DaemonState::interrupt_went_overdue`]).
pub async fn interrupt(state: Arc<DaemonState>, pending: PendingInterrupt) {
    let asked = tokio::task::spawn_blocking(move || pending.write())
        .await
        .ok()
        .flatten();
    let Some(asked) = asked else {
        return;
    };
    tokio::time::sleep(state.interrupt_overdue()).await;
    let _ = tokio::task::spawn_blocking(move || state.interrupt_went_overdue(asked)).await;
}
