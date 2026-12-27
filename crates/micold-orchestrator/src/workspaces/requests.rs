//! The web client's workspace requests that a daemon answers: each names one use case and its
//! answer. The one that streams, [`super::follow_setup`], is called on its own.

use micold_core::platform::client_api::messages::{clone_refusal, RequestBody, ServerBody};
use micold_core::trackers::github_url::parse_github_url;

use super::{
    add_project, clone_project, create_worktree, forget_project, list_branches, project_setup,
    run_setup,
};
use crate::fleet::directory::{unsupported, ApiError, InProcess};

/// The answer to `body`; a request that is not a workspace one is `unsupported`.
pub(crate) async fn answer(host: &InProcess, body: RequestBody) -> Result<ServerBody, ApiError> {
    Ok(match body {
        RequestBody::AddProject { daemon, path, url } => match (path, url) {
            (Some(path), None) => {
                add_project::run(host, &daemon, &path).await?;
                ServerBody::Ok
            }
            (None, Some(url)) => {
                let repo = parse_github_url(&url).map_err(|_| {
                    ApiError::refused(clone_refusal::INVALID_URL, "not a GitHub repository URL")
                })?;
                let project = clone_project::run(host, &daemon, &repo).await?;
                ServerBody::ProjectAdded { project }
            }
            _ => {
                return Err(ApiError::refused(
                    clone_refusal::BAD_REQUEST,
                    "give exactly one of `path` and `url`",
                ))
            }
        },
        RequestBody::ForgetProject { daemon, project } => {
            forget_project::run(host, &daemon, &project).await?;
            ServerBody::Ok
        }
        RequestBody::ListBranches { daemon, project } => ServerBody::Branches {
            rows: list_branches::run(host, &daemon, &project).await?,
        },
        RequestBody::CreateWorktree {
            daemon,
            project,
            branch,
            from,
        } => ServerBody::WorktreeCreated {
            location: create_worktree::run(host, &daemon, &project, &branch, &from).await?,
        },
        RequestBody::GetProjectSetup { daemon, project } => ServerBody::ProjectSetup {
            command: project_setup::read(host, &daemon, &project).await?,
        },
        RequestBody::SetProjectSetup {
            daemon,
            project,
            command,
        } => ServerBody::ProjectSetup {
            command: project_setup::set(host, &daemon, &project, command.as_deref()).await?,
        },
        RequestBody::RunSetup {
            daemon,
            project,
            location,
        } => {
            run_setup::start(host, &daemon, &project, &location).await?;
            ServerBody::Ok
        }
        RequestBody::StopSetup {
            daemon,
            project,
            location,
        } => {
            run_setup::stop(host, &daemon, &project, &location).await?;
            ServerBody::Ok
        }
        _ => return Err(unsupported()),
    })
}
