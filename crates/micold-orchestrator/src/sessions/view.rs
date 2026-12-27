//! What one `/api/ws` socket has in view (#2061 M5g1, contracts/structured-ws.md *report_view*):
//! the orchestrator reports it to the session's daemon as a window of its own, so an unread
//! session the user is looking at is read, and an attention event for it is not counted while the
//! window has focus. The report lives as long as its conversation: dropping the handle ends the
//! conversation, and the daemon forgets the report with the connection (feature 039, W1.2).

use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::sessions::session::SessionId;
use tokio::task::JoinHandle;

use crate::fleet::list::Conversation;

/// A socket's report of one session in view: it ends when this is dropped.
#[derive(Debug)]
pub struct ViewHandle(JoinHandle<()>);

impl Drop for ViewHandle {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Report `session` in view, with keyboard focus, on `conversation` until the handle drops. The
/// report is best effort and made in the background: a daemon that goes away ends it, and the
/// client reports again when the daemon is back.
pub(crate) fn spawn(conversation: Conversation, session: SessionId) -> ViewHandle {
    ViewHandle(tokio::spawn(run(conversation, session)))
}

async fn run(mut conversation: Conversation, session: SessionId) {
    loop {
        match conversation.recv().await {
            Ok(DaemonMsg::Welcome { .. }) => break,
            Ok(_) => {}
            Err(_) => return,
        }
    }
    let report = ClientMsg::WindowView {
        focused: true,
        in_view: Some(session),
    };
    if conversation.send(&report).is_err() {
        return;
    }
    // The daemon holds the report while this connection lasts; read what it sends so its queue
    // never fills.
    while conversation.recv().await.is_ok() {}
}
