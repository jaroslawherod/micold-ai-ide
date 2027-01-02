//! #3508: a stand's orchestrator does what is due soon after its clock says so. The tests move the clock
//! and then wait, so with the intervals of production they waited most of their time for the next tick.

use std::time::Instant;

use serde_json::json;

use super::*;

/// Forty steps of 8 s of the clock, each answered by a ping of every daemon: 20 real seconds and more when
/// a link is only checked every second, and about 2 when the stand asks for the check.
const CLOCK: u64 = 320;

#[tokio::test(flavor = "multi_thread")]
async fn what_the_clock_makes_due_is_done_without_the_intervals_of_production() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    // Its daemon says nothing by itself once it rests, unlike one with a turn to follow.
    stand.briefed(&office).await;

    let started = Instant::now();
    stand.passes(CLOCK).await;
    let took = started.elapsed();
    assert!(
        took < Duration::from_secs(12),
        "the pings wait for the next second: {took:?}"
    );

    let script = json!({"repo": "acme/a", "number": 799, "branch": "docs", "head": "0ld0"});
    stand.listener.github.pull("acme/a", 799, script);
    let watch = json!({"project": A, "number": 799});
    stand.call(&office, "watch_pr", watch).await.unwrap();
    let reads = || {
        let requests = stand.listener.github.requests().into_iter();
        requests.filter(|r| r.path == "/graphql").count()
    };
    let first = reads();
    // Three more take a minute with the 20 s between two reads in production.
    until("the pull request is read again and again", async || {
        reads() >= first + 3
    })
    .await;
}
