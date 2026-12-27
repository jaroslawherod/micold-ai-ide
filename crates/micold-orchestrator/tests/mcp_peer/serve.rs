//! Target serving (T011): an identity the target does not hold is `not_found`.

use micold_core::platform::mcp::errors::ErrorCategory;
use micold_core::platform::mcp::peer::{PeerOp, PeerTarget, ReadOp};
use micold_core::platform::protocol::routing::{ListKind, WireDaemonId};
use micold_core::workspaces::project_identity::ProjectIdentity;

use crate::support::Orchestrator;
use crate::{Peer, PROJECT};

#[tokio::test(flavor = "multi_thread")]
async fn serving_an_identity_the_daemon_does_not_hold_is_not_found() {
    let orchestrator = Orchestrator::start().await;
    let b = Peer::start(&orchestrator, "beta", PROJECT, 2).await;
    let stranger = ProjectIdentity::new("local:/tmp/not-served-here").unwrap();
    let caller = WireDaemonId::new("alpha").unwrap();
    let err = micold_daemon::platform::mcp::peer_serve::serve(
        b.state().clone(),
        caller.clone(),
        stranger.clone(),
        PeerOp::List {
            kind: ListKind::Sessions,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(err.category, ErrorCategory::NotFound);
    let read = PeerOp::Read {
        target: PeerTarget {
            daemon: caller.clone(),
            local_ref: b.session.0.to_string(),
        },
        op: ReadOp::GetSession,
    };
    let err =
        micold_daemon::platform::mcp::peer_serve::serve(b.state().clone(), caller, stranger, read)
            .await
            .unwrap_err();
    assert_eq!(err.category, ErrorCategory::NotFound);
}
