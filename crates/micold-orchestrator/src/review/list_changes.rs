//! The changed files of a location against its base (#2098).

use micold_core::platform::client_api::messages::{ChangeBase, ChangeBaseUnknown, ChangedFile};
use micold_core::platform::protocol::messages as wire;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};

use super::host::{open_location, web_file};
use crate::fleet::ask::{no_answer, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};

/// The header and the rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChangeListing {
    /// The checked-out branch; `None` when detached.
    pub(crate) branch: Option<String>,
    /// What the files are compared with.
    pub(crate) base: ChangeBase,
    /// Commits ahead of the base's branch.
    pub(crate) ahead: Option<u32>,
    /// Commits behind the base's branch.
    pub(crate) behind: Option<u32>,
    /// The changed files.
    pub(crate) files: Vec<ChangedFile>,
    /// Every changed file.
    pub(crate) total: u32,
    /// `total` minus the rows sent.
    pub(crate) omitted: u32,
}

/// The changes of `location` on `daemon`.
pub(crate) async fn run<H: DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
) -> Result<ChangeListing, ApiError> {
    let mut at = open_location(host, daemon, project, location).await?;
    let ask = ClientMsg::ChangeList {
        req: REQ,
        project: at.project,
        worktree: at.worktree,
    };
    let OperationResult::ChangeList {
        branch,
        base,
        ahead,
        behind,
        files,
        total,
        omitted,
    } = host.ask_slow(&mut at.link, &ask).await?
    else {
        return Err(no_answer("change list"));
    };
    let base = match base {
        wire::ChangeBase::MergeBase { branch } => ChangeBase::MergeBase { branch },
        wire::ChangeBase::Unknown { reason } => ChangeBase::Unknown {
            reason: match reason {
                wire::ChangeBaseUnknown::NoDefaultBranch => ChangeBaseUnknown::NoDefaultBranch,
                wire::ChangeBaseUnknown::NoCommonHistory => ChangeBaseUnknown::NoCommonHistory,
            },
        },
        wire::ChangeBase::Head => ChangeBase::Head,
    };
    Ok(ChangeListing {
        branch,
        base,
        ahead,
        behind,
        files: files.into_iter().map(web_file).collect(),
        total,
        omitted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::{Scripted, PROJECT};
    use micold_core::platform::client_api::messages::ErrorCode;

    #[tokio::test]
    async fn the_root_and_a_worktree_are_listed_and_an_unknown_location_is_not_asked_for() {
        let host = Scripted::new(|_| {
            Ok(OperationResult::ChangeList {
                branch: Some("feat".into()),
                base: wire::ChangeBase::Unknown {
                    reason: wire::ChangeBaseUnknown::NoCommonHistory,
                },
                ahead: Some(1),
                behind: None,
                files: Vec::new(),
                total: 3,
                omitted: 3,
            })
        });
        let listing = run(&host, "d", PROJECT, &format!("{PROJECT}#feat"))
            .await
            .unwrap();
        let reason = ChangeBaseUnknown::NoCommonHistory;
        assert_eq!(listing.base, ChangeBase::Unknown { reason });
        assert_eq!((listing.total, listing.omitted), (3, 3));
        run(&host, "d", PROJECT, &format!("{PROJECT}#"))
            .await
            .unwrap();
        let gone = run(&host, "d", PROJECT, &format!("{PROJECT}#gone")).await;
        assert_eq!(gone.unwrap_err().code, ErrorCode::NotFound);
        let asked: Vec<_> = host
            .asked()
            .into_iter()
            .map(|ask| match ask {
                ClientMsg::ChangeList { worktree, .. } => worktree,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(asked, [Some("feat".to_owned()), None]);
    }
}
