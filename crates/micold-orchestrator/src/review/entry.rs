//! A location's review entry: its comments, whether a send is in progress and its marks (#2061
//! M5e2, M5e3). Every review use case reads the entry back on the conversation it acted on, so its
//! answer is what the daemon holds after it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use micold_core::platform::client_api::messages::{ErrorCode, ReviewComment, ReviewMark};
use micold_core::platform::mcp::peer::CREATE_DEADLINE;
use micold_core::platform::protocol::messages as wire;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult, ReviewEditOp};
use micold_core::review::comment::Scope;

use super::host::Opened;
use super::review_relay::{self, ChangeIds, PrIds};
use crate::fleet::ask::{no_answer, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};
use crate::trackers::github_api::Issues;
use crate::trackers::host::GithubReads;

/// How long a review read waits, in all, on GitHub for its pull request marks' currency (#2061
/// M5e5): past it the marks not yet read have no `current`, and the comments still answer.
const PR_MARKS_DEADLINE: Duration = Duration::from_secs(10);

/// The answer to the review requests: the comments, whether a send is in progress, the marks.
pub(crate) type ReviewEntry = (Vec<ReviewComment>, bool, Vec<ReviewMark>);

/// The change ids an action read already, which the read back then does not ask for again.
#[derive(Default)]
pub(crate) struct Known {
    /// The working tree's.
    pub(crate) ids: Option<ChangeIds>,
    /// Each pull request's.
    pub(crate) pr_ids: BTreeMap<u64, PrIds>,
}

/// The daemon's edit `op` of the entry `at`.
pub(crate) fn edit<L>(at: &Opened<L>, op: ReviewEditOp) -> ClientMsg {
    ClientMsg::ReviewEdit {
        req: REQ,
        project: at.project.clone(),
        worktree_dir: at.worktree.clone().unwrap_or_default(),
        edit: op,
    }
}

/// Have the daemon take `change`, then read the entry back. After a stored change a failed read is
/// not a refusal: the change stands.
pub(crate) async fn change<H: GithubReads + DaemonAsk>(
    host: &H,
    mut at: Opened<H::Link>,
    change: ClientMsg,
    known: Known,
) -> Result<ReviewEntry, ApiError> {
    host.ask(&mut at.link, &change, CREATE_DEADLINE).await?;
    let read = ask_entry(host, &mut at).await.map_err(|e| {
        ApiError::new(
            ErrorCode::Internal,
            format!("the change was stored but the review could not be read back: {e:?}"),
        )
    })?;
    entry(host, at, read, known).await
}

/// Read the entry.
pub(crate) async fn read<H: GithubReads + DaemonAsk>(
    host: &H,
    mut at: Opened<H::Link>,
) -> Result<ReviewEntry, ApiError> {
    let read = ask_entry(host, &mut at).await?;
    entry(host, at, read, Known::default()).await
}

async fn ask_entry<H: DaemonAsk>(
    host: &H,
    at: &mut Opened<H::Link>,
) -> Result<OperationResult, ApiError> {
    let ask = ClientMsg::ReviewRead {
        req: REQ,
        project: at.project.clone(),
        worktree_dir: at.worktree.clone().unwrap_or_default(),
    };
    host.ask(&mut at.link, &ask, CREATE_DEADLINE).await
}

/// The web's entry for the daemon's `read`, its marks compared with the files' change ids now.
async fn entry<H: GithubReads + DaemonAsk>(
    host: &H,
    mut at: Opened<H::Link>,
    read: OperationResult,
    known: Known,
) -> Result<ReviewEntry, ApiError> {
    let OperationResult::Review {
        comments,
        sending,
        marks,
    } = read
    else {
        return Err(no_answer("review entry"));
    };
    let Known {
        mut ids,
        mut pr_ids,
    } = known;
    if ids.is_none() && marks.iter().any(|m| m.scope == Scope::WorkingTree) {
        // Unreadable change ids (a removed worktree, a git error) leave the marks' currency
        // unknown; the comments still read.
        match change_ids(host, &mut at).await {
            Ok(read) => ids = Some(read),
            Err(e) => tracing::warn!(?e, "review marks: change ids unreadable"),
        }
    }
    // One `PrChanges` read per pull request with a mark, within PR_MARKS_DEADLINE in all; an
    // unreadable one (GitHub refuses, status turned off, too slow) leaves its marks' currency
    // unknown (#2061 M5e5). A refusal is an answer, so the next read goes on; any other failure
    // stops them, as a late answer would be taken for the next one's.
    let prs: BTreeSet<u64> = marks
        .iter()
        .filter_map(|m| match m.scope {
            Scope::PullRequest(n) => Some(n),
            Scope::WorkingTree => None,
        })
        .filter(|n| !pr_ids.contains_key(n))
        .collect();
    let reads = async {
        for pr in prs {
            match pr_change_ids(host, &mut at, pr).await {
                Ok(read) => {
                    pr_ids.insert(pr, read);
                }
                Err(e) => {
                    tracing::warn!(?e, pr, "review marks: pull request ids unreadable");
                    if e.code != ErrorCode::Refused {
                        break;
                    }
                }
            }
        }
    };
    if tokio::time::timeout(PR_MARKS_DEADLINE, reads)
        .await
        .is_err()
    {
        tracing::warn!("review marks: pull request ids not read in time");
    }
    Ok((
        comments.iter().map(review_relay::web_comment).collect(),
        sending,
        marks
            .iter()
            .map(|m| review_relay::web_mark(m, ids.as_ref(), &pr_ids))
            .collect(),
    ))
}

/// The change id of every changed file of the location, by path (#2061 M5e3).
pub(crate) async fn change_ids<H: DaemonAsk>(
    host: &H,
    at: &mut Opened<H::Link>,
) -> Result<ChangeIds, ApiError> {
    let ask = ClientMsg::ChangeIds {
        req: REQ,
        project: at.project.clone(),
        worktree: at.worktree.clone(),
    };
    match host.ask(&mut at.link, &ask, CREATE_DEADLINE).await? {
        OperationResult::ChangeIds { ids } => {
            Ok(ids.into_iter().map(|f| (f.path, f.change)).collect())
        }
        _ => Err(no_answer("change ids")),
    }
}

/// Pull request `pr`'s change ids, with whether they cover every file of it (#2061 M5e5).
pub(crate) async fn pr_change_ids<H: GithubReads>(
    host: &H,
    at: &mut Opened<H::Link>,
    pr: u64,
) -> Result<PrIds, ApiError> {
    let read = pr_read(host, &mut at.link, &at.project, pr).await?;
    Ok(PrIds {
        ids: read.ids,
        complete: read.omitted == 0,
    })
}

/// A pull request's changed files.
pub(crate) struct PrRead {
    pub(crate) files: Vec<wire::ChangedFile>,
    /// Every changed file.
    pub(crate) total: u32,
    /// Those left out of `files` and `ids`.
    pub(crate) omitted: u32,
    pub(crate) ids: ChangeIds,
}

/// The files of pull request `pr` of the project at `project`.
pub(crate) async fn pr_read<H: GithubReads>(
    host: &H,
    link: &mut H::Link,
    project: &Path,
    pr: u64,
) -> Result<PrRead, ApiError> {
    let ask = ClientMsg::PrChanges {
        req: REQ,
        project: project.to_path_buf(),
        number: pr,
    };
    let OperationResult::PrChanges {
        files,
        total,
        omitted,
        ids,
    } = host.github_read(link, &ask, Issues::DaemonSwitch).await?
    else {
        return Err(no_answer("pull request files"));
    };
    Ok(PrRead {
        files,
        total,
        omitted,
        ids: ids.into_iter().map(|f| (f.path, f.change)).collect(),
    })
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! What a daemon answers about an entry.

    use super::*;
    use micold_core::platform::protocol::messages::FileChangeId;
    use micold_core::review::marks::{ChangeId, ReviewMark as WireMark};
    use micold_core::review::RelPath;

    pub(crate) fn change_id(c: char) -> ChangeId {
        serde_json::from_value(serde_json::json!(c.to_string().repeat(40))).unwrap()
    }

    /// The change ids of `files`, each on `c`.
    pub(crate) fn on(files: &[&str], c: char) -> Vec<FileChangeId> {
        files
            .iter()
            .map(|path| FileChangeId {
                path: (*path).to_owned(),
                change: change_id(c),
            })
            .collect()
    }

    /// An entry with a mark of `a.rs` on change `a` in each of `scopes`.
    pub(crate) fn marked(scopes: &[Scope]) -> OperationResult {
        OperationResult::Review {
            comments: Vec::new(),
            sending: false,
            marks: scopes
                .iter()
                .map(|scope| WireMark {
                    scope: *scope,
                    path: RelPath::from_wire("a.rs").unwrap(),
                    change: change_id('a'),
                })
                .collect(),
        }
    }
}
