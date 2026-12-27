//! The web client's review requests: each names one use case and its answer.

use micold_core::platform::client_api::messages::{RequestBody, ServerBody};

use super::entry::ReviewEntry;
use super::file_diff::FileDiffRequest;
use super::pr_file_diff::PrFileRequest;
use super::set_reviewed::ReviewedFile;
use super::{
    edit_review, file_diff, get_review, list_changes, list_pr_changes, pr_file_diff, review_status,
    send_review, set_reviewed,
};
use crate::fleet::directory::{unsupported, ApiError, InProcess};

/// The answer to `body`; a request that is not a review one is `unsupported`.
pub(crate) async fn answer(host: &InProcess, body: RequestBody) -> Result<ServerBody, ApiError> {
    Ok(match body {
        RequestBody::ReviewStatus { daemon, project } => {
            let (rows, pull_requests, issues) = review_status::run(host, &daemon, &project).await?;
            ServerBody::ReviewStatus {
                rows,
                pull_requests,
                issues,
            }
        }
        RequestBody::ListChanges {
            daemon,
            project,
            location,
        } => {
            let l = list_changes::run(host, &daemon, &project, &location).await?;
            ServerBody::ChangeList {
                branch: l.branch,
                base: l.base,
                ahead: l.ahead,
                behind: l.behind,
                files: l.files,
                total: l.total,
                omitted: l.omitted,
            }
        }
        RequestBody::ListPrChanges {
            daemon,
            project,
            pr,
        } => {
            let (files, total, omitted) = list_pr_changes::run(host, &daemon, &project, pr).await?;
            ServerBody::PrChangeList {
                files,
                total,
                omitted,
            }
        }
        RequestBody::FileDiff {
            daemon,
            project,
            location,
            path,
            from,
            force_large,
        } => {
            let file = FileDiffRequest {
                path,
                from,
                force_large,
            };
            let diff = file_diff::run(host, &daemon, &project, &location, file).await?;
            ServerBody::FileDiff { diff }
        }
        RequestBody::PrFileDiff {
            daemon,
            project,
            location,
            pr,
            path,
            force_large,
        } => {
            let file = PrFileRequest {
                pr,
                path,
                force_large,
            };
            let (diff, pr) = pr_file_diff::run(host, &daemon, &project, &location, file).await?;
            ServerBody::PrFileDiff { diff, pr }
        }
        RequestBody::GetReview {
            daemon,
            project,
            location,
        } => entry(get_review::run(host, &daemon, &project, &location).await?),
        RequestBody::EditReview {
            daemon,
            project,
            location,
            edit,
        } => entry(edit_review::run(host, &daemon, &project, &location, &edit).await?),
        RequestBody::SetReviewed {
            daemon,
            project,
            location,
            path,
            reviewed,
            pr,
        } => {
            let file = ReviewedFile { path, reviewed, pr };
            entry(set_reviewed::run(host, &daemon, &project, &location, &file).await?)
        }
        RequestBody::SendReview {
            daemon,
            project,
            location,
            pr,
        } => entry(send_review::run(host, &daemon, &project, &location, pr).await?),
        _ => return Err(unsupported()),
    })
}

fn entry((comments, sending, marks): ReviewEntry) -> ServerBody {
    ServerBody::Review {
        comments,
        sending,
        marks,
    }
}
