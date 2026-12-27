//! The plan of a task as one comment on its GitHub issue (#2814 FR-022, plan *Plan and fast
//! path*): posted once, then edited. A run claims the plan before it sends, sends the version it
//! read and stores that one, so a plan recorded meanwhile is sent by the next run. The item never
//! waits for it.

use std::sync::{Mutex, TryLockError};

use micold_core::coordination::pr_monitor::CiReason;

use crate::coordination::board_store::DuePlan;
use crate::coordination::queue_store::SqlQueueStore;
use crate::trackers::github_writes::put_comment;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer};

/// The age of a claim after which its run sends no more request, in seconds.
const SEND_SECS: i64 = 20;

/// Where a plan is posted.
pub struct Target {
    /// The repository on GitHub.
    pub repo: micold_core::trackers::github::GithubRepo,
    /// The sender with the project's token.
    pub gh: Box<dyn GhRest>,
}

/// The hidden text that finds the comment of `task` again.
pub fn marker(task: &str) -> String {
    format!("<!-- micold-plan:{task} -->")
}

/// Seconds until the next try, by how long the plan waits already: 1, 5, then 15 minutes.
fn retry_after(waited: i64) -> i64 {
    match waited {
        ..60 => 60,
        60..360 => 300,
        _ => 900,
    }
}

/// Sends a run's requests only while its claim is young: the next run takes it over at 60 s, and a
/// request may take 30.
struct Claimed<'a> {
    gh: &'a dyn GhRest,
    clock: &'a dyn Fn() -> i64,
    since: i64,
}

impl GhRest for Claimed<'_> {
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<(u16, serde_json::Value), NoAnswer> {
        if (self.clock)() - self.since > SEND_SECS {
            return Err(NoAnswer);
        }
        self.gh.send(method, path, body)
    }
}

/// Posts every plan that is due, each claimed at its own time by `clock` (Unix seconds).
/// `target_of` resolves a plan's repository and token. A run that finds `posting` held posts
/// nothing: the holder, or the next run, does. Whether any row changed.
pub fn post_due(
    queue: &SqlQueueStore,
    posting: &Mutex<()>,
    clock: &dyn Fn() -> i64,
    target_of: &dyn Fn(&DuePlan) -> Result<Target, CiReason>,
) -> Result<bool, micold_core::fleet::store::StoreError> {
    let _run = match posting.try_lock() {
        Ok(run) => run,
        Err(TryLockError::Poisoned(run)) => run.into_inner(),
        Err(TryLockError::WouldBlock) => return Ok(false),
    };
    let mut any = false;
    for due in queue.due_plans(clock())? {
        let now = clock();
        if !queue.claim_plan(&due, now)? {
            continue;
        }
        any = true;
        let mark = marker(&due.task);
        let body = format!("{mark}\n**Plan** for \"{}\"\n\n{}", due.title, due.body);
        let sent = target_of(&due).and_then(|t| {
            let gh = Claimed {
                gh: &*t.gh,
                clock,
                since: now,
            };
            put_comment(
                &gh,
                &t.repo,
                due.issue,
                due.comment.as_deref(),
                &mark,
                &body,
            )
        });
        match sent {
            Ok(comment) => queue.plan_posted(&due, &comment, now)?,
            Err(reason) => {
                tracing::info!(task = %due.task, reason = reason.as_str(), "plan not posted");
                let failed = clock();
                let next = failed + retry_after(failed - due.recorded_at);
                queue.plan_failed(&due, reason.as_str(), next, now)?;
            }
        }
    }
    Ok(any)
}
