//! The plan of a task as one comment on its GitHub issue (#2814 FR-022, plan *Plan and fast
//! path*): posted once, then edited. A run claims the plan before it sends, sends the version it
//! read and stores that one, so a plan recorded meanwhile is sent by the next run. The item never
//! waits for it.

use micold_core::orchestrator::pr_monitor::CiReason;

use super::db::board::DuePlan;
use super::db::queue::SqlQueueStore;
use super::github_writes::{put_comment, GhRest};

/// Where a plan is posted.
pub struct Target {
    /// The repository on GitHub.
    pub repo: micold_core::github::GithubRepo,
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

/// Posts every plan that is due. `target_of` resolves a plan's repository and token. Whether any
/// row changed.
pub fn post_due(
    queue: &SqlQueueStore,
    _posting: &std::sync::Mutex<()>,
    clock: &dyn Fn() -> i64,
    target_of: &dyn Fn(&DuePlan) -> Result<Target, CiReason>,
) -> Result<bool, micold_core::orchestrator::StoreError> {
    let now = clock();
    let mut any = false;
    for due in queue.due_plans(now)? {
        if !queue.claim_plan(&due, now)? {
            continue;
        }
        any = true;
        let mark = marker(&due.task);
        let body = format!("{mark}\n**Plan** for \"{}\"\n\n{}", due.title, due.body);
        let sent = target_of(&due).and_then(|t| {
            put_comment(
                &*t.gh,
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
                let next = now + retry_after(now - due.recorded_at);
                queue.plan_failed(&due, reason.as_str(), next, now)?;
            }
        }
    }
    Ok(any)
}
