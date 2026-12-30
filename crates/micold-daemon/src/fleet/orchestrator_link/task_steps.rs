//! Tells the orchestrator which steps of the tasks ran (#3061, contracts/steps.md *Link*): once a second
//! it looks at what the sessions' flows are read from, and sends the steps of each that changed; after
//! linking and every [`ALL_EVERY`] those of all, so that one that was lost or refused comes again.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use micold_core::platform::protocol::messages::{ClientMsg, TaskFlowRef};
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior};

use crate::platform::state::DaemonState;
use crate::platform::task_flows::TaskFlows;

/// How often it looks.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How often the steps of every flow are sent.
pub const ALL_EVERY: Duration = Duration::from_secs(60);

/// What was sent on one link.
#[derive(Default)]
struct Sent {
    /// By the digest of its flow, what its steps were read from.
    stamps: HashMap<String, Option<(SystemTime, u64)>>,
    /// When those of all were sent.
    all_at: Option<Instant>,
}

impl Sent {
    /// The messages due at `now` for the flows `in_use` that `flows` keeps. **Blocking**.
    fn due(
        &mut self,
        now: Instant,
        flows: &dyn TaskFlows,
        in_use: &[TaskFlowRef],
    ) -> Vec<ClientMsg> {
        self.stamps
            .retain(|digest, _| in_use.iter().any(|flow| flow.digest == *digest));
        let all = self.all_at.is_none_or(|at| now >= at + ALL_EVERY);
        if all {
            self.all_at = Some(now);
        }
        let mut due = Vec::new();
        for flow in in_use {
            // Before the steps are read: a change meanwhile is another one.
            let stamp = flows.steps_stamp(flow);
            let last = self.stamps.insert(flow.digest.clone(), stamp);
            if !all && last == Some(stamp) {
                continue;
            }
            match flows.steps(flow) {
                Ok(Some(steps)) => due.push(ClientMsg::TaskSteps {
                    task: flow.task.clone(),
                    digest: flow.digest.clone(),
                    steps,
                }),
                // Whoever keeps them said why in the log.
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(task = flow.task.as_str(), %error, "the steps of a task were not sent");
                }
            }
        }
        due
    }
}

/// Sends the steps of the flows in use in `state` on `out` for as long as the link stands.
pub async fn send(
    state: Arc<DaemonState>,
    out: mpsc::Sender<Bytes>,
    encode: fn(&ClientMsg) -> Bytes,
) {
    let mut sent = Sent::default();
    let mut look = tokio::time::interval(LOOK_EVERY);
    look.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let now = look.tick().await;
        let state = Arc::clone(&state);
        let looked = tokio::task::spawn_blocking(move || {
            let due = match state.flows_in_use() {
                Some((flows, in_use)) => sent.due(now, &*flows, &in_use),
                None => Vec::new(),
            };
            (sent, due)
        });
        let Ok((kept, due)) = looked.await else {
            return;
        };
        sent = kept;
        for message in due {
            if out.send(encode(&message)).await.is_err() {
                return; // The link ended.
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use micold_core::coordination::task_flow::digest;
    use micold_core::coordination::work_order::TaskId;

    use super::*;
    use crate::coordination::task_flows::StoredFlows;

    /// The flows of `t-1` and `t-2`, each with its worker's journal.
    struct Kept {
        data: tempfile::TempDir,
        flows: StoredFlows,
        named: Vec<TaskFlowRef>,
        sent: Sent,
        start: Instant,
    }

    impl Kept {
        fn new() -> Self {
            let data = tempfile::tempdir().unwrap();
            let flows = StoredFlows::installed(data.path());
            let bundle = of_the_flow_program("bundles/1/bundle.json");
            let context = of_the_flow_program("bundles/1/context.json");
            let named = ["t-1", "t-2"].map(|task| {
                let context = context.replace("t-1", task);
                let flow = TaskFlowRef {
                    task: TaskId::new(task),
                    digest: digest(&bundle, &context),
                };
                flows.put(&flow, &bundle, &context).unwrap();
                flow
            });
            let kept = Self {
                data,
                flows,
                named: named.into(),
                sent: Sent::default(),
                start: Instant::now(),
            };
            kept.writes(0, "passed.json");
            kept
        }

        fn writes(&self, flow: usize, journal: &str) {
            let TaskFlowRef { task, digest } = &self.named[flow];
            let at = self.data.path().join("task-flows").join(task.as_str());
            let text = of_the_flow_program(&format!("steps/{journal}"));
            std::fs::write(at.join(format!("{digest}.journal.json")), text).unwrap();
        }

        /// The tasks whose steps are sent `after` seconds.
        fn sends(&mut self, after: u64) -> Vec<String> {
            let now = self.start + Duration::from_secs(after);
            let due = self.sent.due(now, &self.flows, &self.named);
            let tasks = due.into_iter().map(|message| match message {
                ClientMsg::TaskSteps { task, steps, .. } => {
                    let read = micold_core::coordination::task_steps::StepsReport::read(&steps);
                    read.unwrap();
                    task.as_str().to_owned()
                }
                other => panic!("no steps: {other:?}"),
            });
            tasks.collect()
        }
    }

    fn of_the_flow_program(name: &str) -> String {
        let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests");
        std::fs::read_to_string(tests.join(name)).unwrap()
    }

    #[test]
    fn a_change_goes_once_and_all_go_after_linking_and_every_minute() {
        let mut kept = Kept::new();
        assert_eq!(kept.sends(0), ["t-1", "t-2"], "after linking");
        assert_eq!(kept.sends(1), [""; 0]);
        kept.writes(1, "failed-exit.json");
        assert_eq!(kept.sends(2), ["t-2"], "its first journal");
        assert_eq!(kept.sends(3), [""; 0]);
        kept.writes(0, "stopped-third-failure.json");
        assert_eq!(kept.sends(4), ["t-1"], "a changed one");
        assert_eq!(kept.sends(59), [""; 0]);
        assert_eq!(kept.sends(60), ["t-1", "t-2"], "a minute after all went");
        assert_eq!(kept.sends(61), [""; 0]);
        // A new link has sent nothing yet.
        kept.sent = Sent::default();
        assert_eq!(kept.sends(62), ["t-1", "t-2"]);
        kept.named.pop();
        assert_eq!(kept.sends(122), ["t-1"], "no session runs by the other");
    }

    #[test]
    fn steps_that_cannot_be_told_are_not_sent() {
        let mut kept = Kept::new();
        kept.writes(0, "../bundles/1/journal.json");
        assert_eq!(kept.sends(0), ["t-2"]);
        kept.writes(0, "passed.json");
        assert_eq!(kept.sends(1), ["t-1"]);
    }
}
