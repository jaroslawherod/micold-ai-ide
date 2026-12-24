//! US6, T048a: a fresh loopback install has no owner and no provider; the first local access link
//! creates the local owner. The release is its own, reinstalled empty for the case: the shared one
//! already has its owner.

use std::process::Command;
use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::ws::Ws;
use serde_json::json;

use crate::support::{sub_of, Api, ORIGIN};

/// The fresh-install release's cluster handle, after reinstalling it empty.
fn fresh_release(shared: &Cluster) -> Cluster {
    let namespace = std::env::var("MICOLD_E2E_FRESH_NAMESPACE")
        .expect("MICOLD_E2E_FRESH_NAMESPACE: run by scripts/e2e/e2e-kind.sh");
    let script = std::env::var("MICOLD_E2E_FRESH_REINSTALL")
        .expect("MICOLD_E2E_FRESH_REINSTALL: run by scripts/e2e/e2e-kind.sh");
    let status = Command::new(script)
        .status()
        .expect("scripts/e2e/e2e-fresh-release.sh runs");
    assert!(status.success(), "the fresh release reinstalls");
    let cluster = Cluster {
        namespace,
        context: shared.context.clone(),
    };
    cluster
        .wait_ready(Duration::from_secs(120))
        .expect("the fresh orchestrator is Ready");
    cluster
}

#[test]
fn the_first_local_link_on_an_empty_install_creates_the_local_owner() {
    let Some(shared) =
        cluster_or_skip("the_first_local_link_on_an_empty_install_creates_the_local_owner")
    else {
        return;
    };
    let cluster = fresh_release(&shared);
    let api = Api::open(&cluster);
    let first = api.sign_in();
    let mut ws = Ws::connect(api.addr, ORIGIN, &first.access_token)
        .expect("the new owner's token is accepted");
    assert_ne!(
        ws.ask(json!({"type": "create_enrollment_token", "ttl_seconds": 600}))
            .unwrap()["code"],
        "forbidden",
        "the local owner is the owner"
    );
    // A second link signs in the same owner: nobody else is made.
    let second = api.sign_in();
    assert_eq!(sub_of(&first.access_token), sub_of(&second.access_token));
}

#[test]
fn a_reinstalled_release_is_empty_again() {
    let Some(shared) = cluster_or_skip("a_reinstalled_release_is_empty_again") else {
        return;
    };
    let cluster = fresh_release(&shared);
    let api = Api::open(&cluster);
    let before = sub_of(&api.sign_in().access_token);
    let cluster = fresh_release(&shared);
    let api = Api::open(&cluster);
    // A new empty install makes a new owner: its id differs.
    assert_ne!(sub_of(&api.sign_in().access_token), before);
}
