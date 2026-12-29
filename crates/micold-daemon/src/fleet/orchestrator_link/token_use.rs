//! Sends what the token use collector holds to the orchestrator (#3141, contracts/link.md): one
//! batch at a time on the link's backup queue, which its writer serves only when no other frame
//! waits. A batch stays in the [`Outbox`] until it is answered `stored: true`.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use micold_core::platform::protocol::messages::ClientMsg;
use tokio::sync::mpsc;

use crate::sessions::token_use::collector::{unix_ms, Outbox};

/// How long an answer is waited for before the batch is sent again.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(30);
/// How long after a `stored: false` the batch is sent again.
pub const RETRY_AFTER: Duration = Duration::from_secs(10);

/// Whether a verdict that listed `listed` takes token use.
pub fn enabled<'a>(listed: impl IntoIterator<Item = &'a String>) -> bool {
    listed
        .into_iter()
        .any(|c| c == micold_core::coordination::work_order::CAP_TOKEN_USE)
}

/// Sends the outbox's batches on `out` for as long as the link stands; `answers` carries each
/// `TokenUseStored`.
pub async fn send(
    outbox: Arc<Outbox>,
    mut answers: mpsc::UnboundedReceiver<(u64, bool)>,
    out: mpsc::Sender<Bytes>,
    encode: fn(&ClientMsg) -> Bytes,
) {
    let mut n = 0_u64;
    loop {
        let mut batch = outbox.next().await;
        n += 1;
        batch.n = n;
        batch.sent_at = unix_ms();
        if out
            .send(encode(&ClientMsg::TokenUse { batch }))
            .await
            .is_err()
        {
            return; // The link ended.
        }
        // An answer to an earlier send is passed over.
        let answer = async {
            loop {
                match answers.recv().await {
                    Some((of, stored)) if of == n => return Some(stored),
                    Some(_) => {}
                    None => return None,
                }
            }
        };
        match tokio::time::timeout(ANSWER_WITHIN, answer).await {
            Ok(Some(true)) => outbox.confirm(),
            Ok(Some(false)) => tokio::time::sleep(RETRY_AFTER).await,
            Ok(None) => return,
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::sessions::token_use::UseBatch;
    use tokio::time::timeout;

    fn batch(session: &str) -> UseBatch {
        UseBatch {
            n: 0,
            sent_at: 0,
            session: session.into(),
            terminal: false,
            project: None,
            requests: Vec::new(),
            entries: Vec::new(),
            at_least: false,
            incomplete: None,
        }
    }

    fn encode(message: &ClientMsg) -> Bytes {
        serde_json::to_vec(message).unwrap().into()
    }

    struct Link {
        answers: mpsc::UnboundedSender<(u64, bool)>,
        out: mpsc::Receiver<Bytes>,
        task: tokio::task::JoinHandle<()>,
    }

    impl Link {
        fn new(outbox: &Arc<Outbox>) -> Self {
            let (answers, taken) = mpsc::unbounded_channel();
            let (tx, out) = mpsc::channel(1);
            let task = tokio::spawn(send(Arc::clone(outbox), taken, tx, encode));
            Self { answers, out, task }
        }

        /// The session and number of the next frame sent within `within`.
        async fn next(&mut self, within: u64) -> Option<(String, u64)> {
            let frame = timeout(Duration::from_secs(within), self.out.recv()).await;
            match serde_json::from_slice(&frame.ok()??).unwrap() {
                ClientMsg::TokenUse { batch } => Some((batch.session, batch.n)),
                other => panic!("not a batch: {other:?}"),
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_next_batch_goes_only_after_the_one_before_is_stored() {
        let outbox = Arc::new(Outbox::default());
        let mut link = Link::new(&outbox);
        assert_eq!(link.next(60).await, None, "nothing to send");
        outbox.push(batch("a"));
        outbox.push(batch("b"));
        let (session, n) = link.next(1).await.unwrap();
        assert_eq!(session, "a");
        assert_eq!(link.next(5).await, None, "one at a time");
        link.answers.send((n, true)).unwrap();
        let (session, second) = link.next(1).await.unwrap();
        assert_eq!(session, "b");
        assert!(second > n);
    }

    #[tokio::test(start_paused = true)]
    async fn a_batch_not_stored_or_not_answered_is_sent_again() {
        let outbox = Arc::new(Outbox::default());
        outbox.push(batch("a"));
        let mut link = Link::new(&outbox);
        let (_, n) = link.next(1).await.unwrap();
        link.answers.send((n, false)).unwrap();
        assert_eq!(link.next(9).await, None);
        let (session, again) = link.next(2).await.unwrap();
        assert_eq!(session, "a");
        assert_ne!(again, n);
        assert_eq!(link.next(29).await, None);
        assert_eq!(link.next(2).await.unwrap().0, "a", "30 s without an answer");
        assert_eq!(outbox.front().unwrap().session, "a");
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_link_sends_the_same_batch_again() {
        let outbox = Arc::new(Outbox::default());
        outbox.push(batch("a"));
        let mut old = Link::new(&outbox);
        old.next(1).await.unwrap();
        old.task.abort();
        let mut new = Link::new(&outbox);
        assert_eq!(new.next(1).await.unwrap().0, "a");
    }

    #[test]
    fn nothing_goes_to_an_orchestrator_without_the_capability() {
        let without = vec![micold_core::coordination::work_order::CAP_DAEMON_FACTS.to_owned()];
        assert!(!enabled(&without));
        assert!(enabled(&vec![
            micold_core::coordination::work_order::CAP_TOKEN_USE.to_owned()
        ]));
    }
}
