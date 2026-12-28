//! The last entries of what a worker's session wrote (`read_session_output`).

use micold_core::coordination::unit::CoordinatorId;
use micold_core::platform::client_api::messages::ContentEntry;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::sessions::structured::plain::MAX_TAIL_BYTES;
use tokio::runtime::Handle;

use super::workers::{api, session_place, Workers};
use crate::coordination::daemons::ReadSession;

/// What one call returns: the newest entries, and whether older text was left out.
#[derive(Debug, serde::Serialize)]
pub struct Output {
    pub output: Vec<ContentEntry>,
    pub truncated: bool,
}

/// The last `lines` lines of what the worker of `id` that `target` names wrote, in at most
/// [`MAX_TAIL_BYTES`] of entries (#2902). **Blocking.**
pub fn run(
    host: &dyn ReadSession,
    handle: &Handle,
    workers: Workers<'_>,
    id: &CoordinatorId,
    target: &str,
    lines: usize,
) -> Result<Output, CoordinatorCallError> {
    let unit = workers.named(id, target)?;
    let snapshot = handle.block_on(host.list());
    let (session, project, _) = session_place(&snapshot, &unit, workers.lost)?;
    let read = host.read_session(&unit.daemon, &project, &session);
    let entries = handle.block_on(read).map_err(api)?;
    Ok(tail(entries, lines))
}

/// The newest of `entries` that fit: `lines` lines of text, where an entry without text counts as
/// one, and [`MAX_TAIL_BYTES`] as they are written in the reply. The oldest one kept loses its
/// first lines, or its first bytes, to fit.
fn tail(entries: Vec<ContentEntry>, lines: usize) -> Output {
    let (mut lines_left, mut bytes_left) = (lines, MAX_TAIL_BYTES);
    let mut output = Vec::new();
    let mut truncated = false;
    for mut entry in entries.into_iter().rev() {
        if lines_left == 0 {
            truncated = true;
            break;
        }
        let count = entry.text.lines().count().max(1);
        if count > lines_left {
            let kept: Vec<&str> = entry.text.lines().skip(count - lines_left).collect();
            entry.text = kept.join("\n");
            entry.truncated = true;
            truncated = true;
        }
        lines_left = lines_left.saturating_sub(count);
        let Some(size) = fit(&mut entry, bytes_left) else {
            truncated = true;
            break;
        };
        truncated |= entry.truncated;
        bytes_left -= size;
        output.push(entry);
    }
    output.reverse();
    Output { output, truncated }
}

/// Cut the start of `entry`'s text so that it takes at most `room` bytes in the reply; the bytes it
/// takes, or `None` when no text of it fits.
fn fit(entry: &mut ContentEntry, room: usize) -> Option<usize> {
    let size = written(entry);
    if size <= room {
        return Some(size);
    }
    let text = std::mem::take(&mut entry.text);
    entry.truncated = true;
    let mut left = room.checked_sub(written(entry))?;
    let mut start = text.len();
    for (at, c) in text.char_indices().rev() {
        // As JSON writes it, which escapes some; less the quotes.
        let cost = serde_json::to_string(&c).map_or(usize::MAX, |json| json.len() - 2);
        let Some(rest) = left.checked_sub(cost) else {
            break;
        };
        (left, start) = (rest, at);
    }
    entry.text = text[start..].to_owned();
    (start < text.len()).then(|| written(entry))
}

/// The bytes `entry` takes in the reply, with the comma before the next one.
fn written(entry: &ContentEntry) -> usize {
    serde_json::to_string(entry).map_or(usize::MAX, |json| json.len() + 1)
}

#[cfg(test)]
mod tests {
    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::platform::client_api::messages::Snapshot;
    use serde_json::json;

    use super::*;
    use crate::coordination::daemons::{Answer, ListSessions};
    use crate::coordination::operations::fixtures::{listed, Board};

    struct Host;

    impl ListSessions for Host {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { listed("s1") }.boxed()
        }
    }

    impl ReadSession for Host {
        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
        ) -> Answer<'a, Vec<ContentEntry>> {
            let said = |n: u32| {
                let entry = json!({ "seq": n, "role": "assistant", "kind": "text", "text": "x" });
                serde_json::from_value(entry).unwrap()
            };
            async move { Ok((1..=3).map(said).collect()) }.boxed()
        }
    }

    #[test]
    fn the_last_entries_are_read_and_only_of_a_worker_of_the_coordinator() {
        let board = Board::new();
        board.worker("one", "s1");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let read = |id: &str, lines| {
            let id = CoordinatorId::new(id);
            board.workers(|w| run(&Host, runtime.handle(), w, &id, "s1", lines))
        };
        assert_eq!(read("c1", 2).unwrap().output.len(), 2);
        assert_eq!(read("c1", 9).unwrap().output.len(), 3);
        assert_eq!(read("c2", 9).unwrap_err().code, "not_found");
    }
}
