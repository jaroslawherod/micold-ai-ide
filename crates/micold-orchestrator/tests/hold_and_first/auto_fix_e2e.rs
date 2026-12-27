//! #3072 end to end: failed checks and merge conflicts reach the worker by themselves, over the real
//! sockets and a scripted GitHub.

use super::*;

const REQUEST: u64 = 3072;

impl Rig {
    /// Pull request [`REQUEST`] into `release/2` at `head`, with green checks, which GitHub calls
    /// `mergeable`.
    async fn release_pull(&self, head: &str, mergeable: &str) {
        let more = json!({"base": "release/2", "mergeable": mergeable});
        self.checks(REQUEST, head, Some("SUCCESS"), more).await;
    }

    /// The bodies of the `returned` messages that the worker of `task` has to read.
    async fn returned(&self, task: &str) -> Vec<Value> {
        let read = self.reads(task).await.into_iter();
        read.filter(|(kind, _)| kind == "returned")
            .map(|(_, body)| serde_json::from_str(&body).unwrap())
            .collect()
    }
}

/// US1, SC-001: with nothing set, a conflict brings the task back and its worker reads how to resolve
/// it. A report without a new commit is refused, one with the conflict resolved goes to CI.
#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_goes_back_to_the_worker_until_it_is_resolved() {
    let rig = Rig::start().await;
    let task = rig.enqueue("Fix the login").await;
    let dir = rig.start_worker(&task).await;
    at_work(&dir).await;
    rig.to_ci(&task, REQUEST).await;

    rig.release_pull("h1", "CONFLICTING").await;
    until("the worker is told of the conflict", 30, async || {
        !rig.returned(&task).await.is_empty()
    })
    .await;
    assert_eq!(rig.item(&task).await.phase_text(), "implement");
    let told = rig.returned(&task).await;
    let [told] = &told[..] else {
        panic!("one message: {told:?}")
    };
    assert_eq!(told["cause"], "conflict", "{told}");
    assert_eq!(told["prs"][0]["conflict"], true, "{told}");
    assert_eq!(told["prs"][0]["base"], "release/2", "{told}");
    let method = "merge origin/release/2 into your branch (no rebase, no force push)";
    let next = told["next"].as_str().unwrap();
    assert!(next.starts_with(method), "{next}");

    let session = rig.session(&task).await;
    let report = json!({"number": REQUEST});
    let refused = rig.call_as(&session, "report_pr", report.clone()).await;
    let refused = refused.unwrap_err();
    assert!(refused.starts_with("conflict_not_resolved"), "{refused}");
    assert!(refused.contains(method), "{refused}");
    assert_eq!(rig.item(&task).await.phase_text(), "implement");

    rig.release_pull("h2", "MERGEABLE").await;
    rig.call_as(&session, "report_pr", report).await.unwrap();
    until("the resolved task leaves IMPLEMENT", 30, async || {
        rig.item(&task).await.phase_text() != "implement"
    })
    .await;
    assert_eq!(rig.returned(&task).await.len(), 1, "told once");
}
