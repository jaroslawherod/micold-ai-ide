//! One file's diff in a location (#2098).

use micold_core::platform::client_api::messages::FileDiff;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};

use super::host::{open_location, web_diff};
use crate::fleet::ask::{no_answer, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};

/// The file whose diff is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileDiffRequest {
    /// The file's path, relative to the location.
    pub(crate) path: String,
    /// The old path of a rename.
    pub(crate) from: Option<String>,
    /// Send a diff over the size limits too.
    pub(crate) force_large: bool,
}

/// The diff of `file` in `location` on `daemon`.
pub(crate) async fn run<H: DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
    file: FileDiffRequest,
) -> Result<FileDiff, ApiError> {
    let mut at = open_location(host, daemon, project, location).await?;
    let ask = ClientMsg::ChangeDiff {
        req: REQ,
        project: at.project,
        worktree: at.worktree,
        path: file.path,
        from: file.from,
        force_large: file.force_large,
    };
    match host.ask_slow(&mut at.link, &ask).await? {
        OperationResult::ChangeDiff { diff } => Ok(web_diff(diff)),
        _ => Err(no_answer("file diff")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::{Scripted, PROJECT};
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::ChangeFileDiff;

    #[tokio::test]
    async fn a_large_diff_is_sent_only_when_it_is_forced_and_a_rename_names_its_old_path() {
        let host = Scripted::new(|ask| match ask {
            ClientMsg::ChangeDiff {
                from, force_large, ..
            } => Ok(OperationResult::ChangeDiff {
                diff: match (force_large, from.as_deref()) {
                    (true, Some("old.rs")) => ChangeFileDiff::ModeOnly,
                    _ => ChangeFileDiff::TooLarge {
                        added: 9,
                        removed: 1,
                    },
                },
            }),
            other => panic!("{other:?}"),
        });
        let file = |force_large| FileDiffRequest {
            path: "new.rs".into(),
            from: Some("old.rs".into()),
            force_large,
        };
        let location = format!("{PROJECT}#feat");
        let large = run(&host, "d", PROJECT, &location, file(false)).await;
        let (added, removed) = (9, 1);
        assert_eq!(large, Ok(FileDiff::TooLarge { added, removed }));
        let forced = run(&host, "d", PROJECT, &location, file(true)).await;
        assert_eq!(forced, Ok(FileDiff::ModeOnly));
        let gone = run(&host, "d", "nope", "nope#", file(true)).await;
        assert_eq!(gone.unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(host.asked().len(), 2);
    }
}
