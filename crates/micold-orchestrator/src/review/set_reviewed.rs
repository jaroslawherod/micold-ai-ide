//! Mark a file of a location's working tree, or of a pull request, reviewed on its change now, or
//! unmark it (#2061 M5e3, M5e5).

use micold_core::platform::protocol::messages::ReviewEditOp;

use super::entry::{self, Known, ReviewEntry};
use super::host::{open_location, Opened};
use super::review_relay::{self, PrIds};
use crate::fleet::ask::DaemonAsk;
use crate::fleet::directory::ApiError;
use crate::trackers::host::GithubReads;

/// The file to mark or unmark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReviewedFile {
    /// The file, relative to the location.
    pub(crate) path: String,
    /// Mark (`true`) or unmark.
    pub(crate) reviewed: bool,
    /// The pull request whose file it is; `None` for the working tree.
    pub(crate) pr: Option<u64>,
}

/// Mark or unmark `file` of `location`; the entry read after it.
pub(crate) async fn run<H: GithubReads + DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
    file: &ReviewedFile,
) -> Result<ReviewEntry, ApiError> {
    let mut at = open_location(host, daemon, project, location).await?;
    // A malformed path or pull request is refused before any read, and so is a pull request's
    // mark on the project root, which has none (the daemon's W18).
    let unmark = review_relay::set_reviewed(&file.path, file.pr, None)?;
    if file.pr.is_some() && file.reviewed && at.worktree.is_none() {
        return Err(ApiError::refused(
            "invalid_input",
            "the project root has no pull request to mark files of",
        ));
    }
    let (op, known) = if file.reviewed {
        mark(host, &mut at, file).await?
    } else {
        (unmark, Known::default())
    };
    let change = entry::edit(&at, op);
    entry::change(host, at, change, known).await
}

/// The mark of `file` on its change now, with the change ids read for it.
async fn mark<H: GithubReads + DaemonAsk>(
    host: &H,
    at: &mut Opened<H::Link>,
    file: &ReviewedFile,
) -> Result<(ReviewEditOp, Known), ApiError> {
    let read = match file.pr {
        None => PrIds {
            ids: entry::change_ids(host, at).await?,
            complete: true,
        },
        Some(pr) => entry::pr_change_ids(host, at, pr).await?,
    };
    let Some(change) = read.ids.get(&file.path).copied() else {
        // Past the daemon's cap the file may be changed but has no id here.
        return Err(if read.complete {
            ApiError::refused(
                "not_changed",
                format!("{} has no change to mark", file.path),
            )
        } else {
            ApiError::refused(
                "not_listed",
                format!("{} is past the pull request's listed files", file.path),
            )
        });
    };
    let op = review_relay::set_reviewed(&file.path, file.pr, Some(change))?;
    let mut known = Known::default();
    match file.pr {
        None => known.ids = Some(read.ids),
        Some(pr) => {
            known.pr_ids.insert(pr, read);
        }
    }
    Ok((op, known))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::review::entry::fixtures::{change_id, marked, on};
    use crate::trackers::host::fixtures::Tracked;
    use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
    use micold_core::review::comment::Scope;

    /// A daemon where `a.rs` is changed, in the working tree and in a pull request that leaves
    /// `omitted` files out.
    fn changed(omitted: u32) -> Tracked {
        Tracked::new(None, move |ask| {
            Ok(match ask {
                ClientMsg::ChangeIds { .. } => OperationResult::ChangeIds {
                    ids: on(&["a.rs"], 'a'),
                },
                ClientMsg::PrChanges { .. } => OperationResult::PrChanges {
                    files: Vec::new(),
                    total: 1 + omitted,
                    omitted,
                    ids: on(&["a.rs"], 'a'),
                },
                ClientMsg::ReviewEdit { .. } => OperationResult::Ack,
                ClientMsg::ReviewRead { .. } => marked(&[Scope::WorkingTree]),
                other => panic!("{other:?}"),
            })
        })
    }

    fn file(path: &str, reviewed: bool, pr: Option<u64>) -> ReviewedFile {
        ReviewedFile {
            path: path.into(),
            reviewed,
            pr,
        }
    }

    async fn reason(host: &Tracked, dir: &str, file: ReviewedFile) -> String {
        let refused = run(host, "d", PROJECT, &format!("{PROJECT}#{dir}"), &file).await;
        refused.unwrap_err().reason.unwrap()
    }

    #[tokio::test]
    async fn a_file_is_marked_on_its_change_now_read_once() {
        let host = changed(0);
        let at = format!("{PROJECT}#feat");
        let (_, _, marks) = run(&host, "d", PROJECT, &at, &file("a.rs", true, None))
            .await
            .unwrap();
        assert_eq!(marks[0].current, Some(true));
        let asked = host.daemon.asked();
        assert_eq!(asked.len(), 3, "the change ids are not read again");
        let ClientMsg::ReviewEdit {
            edit: ReviewEditOp::SetReviewed { change, .. },
            ..
        } = &asked[1]
        else {
            panic!("{asked:?}")
        };
        assert_eq!(*change, Some(change_id('a')));
    }

    #[tokio::test]
    async fn a_file_without_a_change_or_past_the_list_is_not_marked() {
        let unchanged = reason(&changed(0), "feat", file("b.rs", true, None)).await;
        assert_eq!(unchanged, "not_changed");
        let past = reason(&changed(3), "feat", file("b.rs", true, Some(7))).await;
        assert_eq!(past, "not_listed");
    }

    #[tokio::test]
    async fn a_mark_that_can_never_be_is_refused_before_any_read() {
        let host = changed(0);
        for (dir, file) in [
            ("", file("a.rs", true, Some(7))),
            ("feat", file("a.rs", true, Some(0))),
            ("feat", file("../a.rs", true, None)),
        ] {
            assert_eq!(reason(&host, dir, file).await, "invalid_input");
        }
        assert!(host.daemon.asked().is_empty());
    }
}
