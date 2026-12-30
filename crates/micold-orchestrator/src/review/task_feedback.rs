//! Feedback on the changes of a task (#3178): the user's note and the draft comments of its
//! worktree go to its worker through the board, never typed into a session the board does not know.

use std::sync::Arc;

use micold_core::coordination::message::MAX_BODY_BYTES;
use micold_core::coordination::work_order::CAP_REVIEW_RENDER;
use micold_core::platform::client_api::messages::{
    ErrorCode, RequestBody, ServerBody, TaskDecision,
};
use micold_core::platform::mcp::peer::CREATE_DEADLINE;
use micold_core::platform::protocol::messages::{ClientMsg, CoordinatorCallError, OperationResult};
use micold_core::review::comment::CommentId;

use super::host::{open_location, Opened};
use super::send_review::pr_head;
use crate::fleet::ask::{no_answer, Capabilities, DaemonAsk, DaemonHost};
use crate::fleet::directory::{ApiError, InProcess, LinkDirectory, REQ};
use crate::platform::runtime::Coordinating;

/// The worktree of the worker's session, on an open conversation with its daemon.
type Worktree = Opened<<InProcess as DaemonHost>::Link>;

pub(crate) async fn run(
    host: &InProcess,
    coordinating: Coordinating,
    by: (String, String),
    body: RequestBody,
) -> Result<ServerBody, ApiError> {
    let RequestBody::SendTaskFeedback {
        task,
        note,
        request_changes,
        with_comments,
        pr,
        heads,
    } = body
    else {
        return Err(crate::fleet::directory::unsupported());
    };
    let coordinating = Arc::new(coordinating);
    let (service, asked) = (Arc::clone(&coordinating), task.clone());
    let session = blocking(move || service.coordination.feedback_session(&asked)).await?;

    let mut parts: Vec<String> = note
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .into_iter()
        .collect();
    let mut drafts = None;
    if with_comments {
        let (at, texts, ids) = render(host, &session, pr).await.map_err(|why| {
            tracing::warn!(task, why = ?why, "feedback: the draft comments could not be read");
            ApiError::refused(
                "offline",
                "the comments of the worker's files cannot be read now: nothing was sent",
            )
        })?;
        parts.extend(texts);
        drafts = Some((at, ids));
    }
    let text = parts.join("\n\n");
    if text.is_empty() {
        return Err(ApiError::refused(
            "note_required",
            "there is nothing to send",
        ));
    }
    if text.len() > MAX_BODY_BYTES {
        return Err(ApiError::refused(
            "too_large",
            "the note and comments are over 16 KiB",
        ));
    }

    let service = Arc::clone(&coordinating);
    let row = blocking(move || {
        service.told(|s| {
            if request_changes {
                let changes = TaskDecision::RequestChanges;
                s.decide_as_user(by, &task, changes, heads, Some(text))
            } else {
                s.feedback_as_user(by, &task, &text)
            }
        })
    })
    .await?;

    // Delivered: a draft left unmarked is only offered again.
    if let Some((mut at, ids)) = drafts.filter(|(_, ids)| !ids.is_empty()) {
        let mark = ClientMsg::ReviewMarkSent {
            req: REQ,
            project: at.project.clone(),
            worktree_dir: at.worktree.clone().unwrap_or_default(),
            ids,
        };
        if let Err(why) = host.ask(&mut at.link, &mark, CREATE_DEADLINE).await {
            tracing::warn!(why = ?why, "feedback: the sent comments were not marked sent");
        }
    }
    Ok(ServerBody::Task { task: row })
}

/// The drafts of the worktree that `session` runs in, of its working tree and of pull request `pr`,
/// as prompts, with their ids.
async fn render(
    host: &InProcess,
    session: &str,
    pr: Option<u64>,
) -> Result<(Worktree, Vec<String>, Vec<CommentId>), ApiError> {
    let list = host.list().await;
    let gone = || ApiError::refused("not_found", "the worker's worktree is not listed");
    let location = list
        .sessions
        .iter()
        .find(|s| s.id == session)
        .and_then(|s| list.locations.iter().find(|l| l.id == s.location_id))
        .ok_or_else(gone)?;
    let project = list
        .projects
        .iter()
        .find(|p| p.id == location.project_id)
        .ok_or_else(gone)?;
    let daemon = project.daemon_id.clone();
    if !host.announced(&daemon, CAP_REVIEW_RENDER) {
        return Err(ApiError::refused("unsupported", "the daemon is older"));
    }
    let mut at = open_location(host, &daemon, &project.id, &location.id).await?;
    let mut scopes = vec![None];
    if let Some(number) = pr {
        scopes.push(Some(pr_head(host, &mut at, number).await?));
    }
    let (mut texts, mut ids) = (Vec::new(), Vec::new());
    for pr in scopes {
        let ask = ClientMsg::ReviewRender {
            req: REQ,
            project: at.project.clone(),
            worktree_dir: at.worktree.clone().unwrap_or_default(),
            pr,
        };
        match host.ask(&mut at.link, &ask, CREATE_DEADLINE).await? {
            OperationResult::ReviewRendered { text, ids: of } => {
                if !text.is_empty() {
                    texts.push(text);
                    ids.extend(of);
                }
            }
            _ => return Err(no_answer("review render")),
        }
    }
    Ok((at, texts, ids))
}

/// A coordination refusal as the client reads it.
fn refused(error: CoordinatorCallError) -> ApiError {
    if error.code == "internal" {
        ApiError::new(ErrorCode::Internal, error.message)
    } else {
        ApiError::refused(error.code, error.message)
    }
}

/// A blocking call of the coordination service, off the runtime's thread.
async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, CoordinatorCallError> + Send + 'static,
) -> Result<T, ApiError> {
    let done = tokio::task::spawn_blocking(call).await;
    done.map_err(|_| ApiError::new(ErrorCode::Internal, "the message store failed"))?
        .map_err(refused)
}
