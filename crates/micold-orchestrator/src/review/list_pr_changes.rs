//! The changed files of a pull request (#2061 M5e5).

use micold_core::platform::client_api::messages::ChangedFile;

use super::entry::pr_read;
use super::host::{numbered, web_file};
use crate::fleet::ask::open_project;
use crate::fleet::directory::ApiError;
use crate::trackers::host::GithubReads;

/// The files, every file's count, and those left out.
pub(crate) type PrChangeListing = (Vec<ChangedFile>, u32, u32);

/// The files of `project`'s pull request `pr`.
pub(crate) async fn run<H: GithubReads>(
    host: &H,
    daemon: &str,
    project: &str,
    pr: u64,
) -> Result<PrChangeListing, ApiError> {
    let pr = numbered(pr)?;
    let (mut link, path) = open_project(host, daemon, project).await?;
    let read = pr_read(host, &mut link, &path, pr).await?;
    let files = read.files.into_iter().map(web_file).collect();
    Ok((files, read.total, read.omitted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::trackers::host::fixtures::Tracked;
    use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};

    #[tokio::test]
    async fn the_counts_are_the_whole_pull_requests_and_number_0_is_refused_unasked() {
        let host = Tracked::new(None, |ask| {
            assert!(matches!(ask, ClientMsg::PrChanges { number: 7, .. }));
            Ok(OperationResult::PrChanges {
                files: Vec::new(),
                total: 400,
                omitted: 100,
                ids: Vec::new(),
            })
        });
        let listed = run(&host, "d", PROJECT, 7).await;
        assert_eq!(listed, Ok((Vec::new(), 400, 100)));
        let zero = run(&host, "d", PROJECT, 0).await.unwrap_err();
        assert_eq!(zero.reason.as_deref(), Some("invalid_input"));
        assert_eq!(host.daemon.asked().len(), 1);
    }
}
