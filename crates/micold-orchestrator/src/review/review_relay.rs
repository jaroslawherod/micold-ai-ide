//! The web's review comments and edits (#2061 M5e2) against the daemon's wire types: the web
//! sends plain strings and numbers, the daemon takes checked ids and scopes.

use std::collections::BTreeMap;

use micold_core::platform::client_api::messages::{
    CommentStatus, ReviewComment, ReviewEdit, ReviewMark, ReviewOutcome, ReviewSide,
};
use micold_core::platform::protocol::messages::ReviewEditOp;
use micold_core::review::comment::{
    CommentId, CommentState, Outcome, PrAnchor, ReviewComment as WireComment, Scope,
};
use micold_core::review::marks::{ChangeId, ReviewMark as WireMark};
use micold_core::review::{RelPath, Side};

use crate::fleet::directory::ApiError;

/// A pull request number is 1 or more: 0 is refused rather than sent as a scope no comment has.
fn scope(pr: Option<u64>) -> Result<Scope, ApiError> {
    match pr {
        None => Ok(Scope::WorkingTree),
        Some(0) => Err(ApiError::refused("invalid_input", "pull request 0")),
        Some(n) => Ok(Scope::PullRequest(n)),
    }
}

fn comment_id(id: &str) -> Result<CommentId, ApiError> {
    uuid::Uuid::parse_str(id)
        .map(CommentId)
        .map_err(|_| ApiError::refused("invalid_input", format!("{id:?} is not a comment id")))
}

/// The daemon's edit for the web's `edit`; an `add` on a pull request carries its anchor, which
/// the daemon checks again (W18).
pub(crate) fn wire_edit(edit: &ReviewEdit) -> Result<ReviewEditOp, ApiError> {
    Ok(match edit {
        ReviewEdit::Add {
            path,
            side,
            start,
            end,
            quote,
            text,
            pr,
        } => ReviewEditOp::Add {
            path: path.clone(),
            side: match side {
                ReviewSide::New => Side::New,
                ReviewSide::Old => Side::Old,
            },
            start: *start,
            end: *end,
            quote: quote.clone(),
            text: text.clone(),
            pr: pr
                .as_ref()
                .map(|a| PrAnchor::checked(a.number, &a.head_branch, &a.head_commit))
                .transpose()
                .map_err(|_| ApiError::refused("invalid_input", "invalid pull request anchor"))?,
        },
        ReviewEdit::SetText { id, text } => ReviewEditOp::SetText {
            id: comment_id(id)?,
            text: text.clone(),
        },
        ReviewEdit::Delete { id } => ReviewEditOp::Delete {
            id: comment_id(id)?,
        },
        ReviewEdit::ClearSent { pr } => ReviewEditOp::ClearSent { scope: scope(*pr)? },
        ReviewEdit::DiscardPending { pr } => ReviewEditOp::DiscardPending { scope: scope(*pr)? },
        ReviewEdit::Mark { id, outcome, note } => ReviewEditOp::Mark {
            id: comment_id(id)?,
            outcome: match outcome {
                ReviewOutcome::Applied => Outcome::Applied,
                ReviewOutcome::Answered => Outcome::Answered,
            },
            note: note.clone(),
        },
    })
}

/// A location's change ids by path, from the daemon's `ChangeIds` (#2061 M5e3).
pub(crate) type ChangeIds = BTreeMap<String, ChangeId>;

/// The daemon's edit marking `path` of the working tree, or of pull request `pr`, reviewed on
/// `change`, or unmarking it (`None`).
pub(crate) fn set_reviewed(
    path: &str,
    pr: Option<u64>,
    change: Option<ChangeId>,
) -> Result<ReviewEditOp, ApiError> {
    let scope = scope(pr)?;
    if RelPath::from_wire(path).is_none() {
        return Err(ApiError::refused(
            "invalid_input",
            format!("{path:?} is not a file path"),
        ));
    }
    Ok(ReviewEditOp::SetReviewed {
        scope,
        path: path.to_owned(),
        change,
    })
}

/// A pull request's change ids, and whether they cover every file of it: the daemon lists at most
/// its cap (#2061 M5e5).
pub(crate) struct PrIds {
    /// The ids by path.
    pub(crate) ids: ChangeIds,
    /// No file was left out.
    pub(crate) complete: bool,
}

/// The web's mark for the daemon's: a mark is current when it is on the file's change id in
/// `ids` (the working tree's) or `pr_ids` (its pull request's); unknown when those were not read,
/// or the file is not among a pull request's listed ids while some were left out.
pub(crate) fn web_mark(
    mark: &WireMark,
    ids: Option<&ChangeIds>,
    pr_ids: &BTreeMap<u64, PrIds>,
) -> ReviewMark {
    let path = mark.path.as_str().to_owned();
    let (pr, current) = match mark.scope {
        Scope::WorkingTree => (None, ids.map(|ids| ids.get(&path) == Some(&mark.change))),
        Scope::PullRequest(n) => (
            Some(n),
            pr_ids.get(&n).and_then(|read| match read.ids.get(&path) {
                Some(change) => Some(change == &mark.change),
                None => read.complete.then_some(false),
            }),
        ),
    };
    ReviewMark { path, pr, current }
}

/// The web's comment for the daemon's.
pub(crate) fn web_comment(c: &WireComment) -> ReviewComment {
    let (status, reply) = match &c.state {
        CommentState::Draft => (CommentStatus::Draft, None),
        CommentState::Sent { .. } => (CommentStatus::Sent, None),
        CommentState::Reported { report, .. } => (
            match report.outcome() {
                Outcome::Applied => CommentStatus::Applied,
                Outcome::Answered => CommentStatus::Answered,
            },
            Some(report.reply().to_owned()).filter(|r| !r.is_empty()),
        ),
    };
    ReviewComment {
        id: c.id.0.to_string(),
        path: c.path.as_str().to_owned(),
        side: match c.side {
            Side::New => ReviewSide::New,
            Side::Old => ReviewSide::Old,
        },
        start: c.range.start(),
        end: c.range.end(),
        quote: c.quote.clone(),
        text: c.text.clone(),
        status,
        reply,
        pr: c.pr.as_ref().map(|pr| pr.number),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::platform::client_api::messages::ErrorCode;
    use serde_json::json;

    /// #2061 M5e5: a pull request's mark is current on its file's id now, not current when the
    /// file left a fully listed pull request, and unknown past the daemon's cap or unread.
    #[test]
    fn a_pull_requests_mark_is_unknown_past_the_listed_files() {
        let id = |c: char| -> ChangeId {
            serde_json::from_value(json!(c.to_string().repeat(40))).unwrap()
        };
        let mark = |path: &str| WireMark {
            scope: Scope::PullRequest(30),
            path: RelPath::from_wire(path).unwrap(),
            change: id('a'),
        };
        let listed = |complete| {
            BTreeMap::from([(
                30,
                PrIds {
                    ids: BTreeMap::from([
                        ("a.rs".to_owned(), id('a')),
                        ("b.rs".to_owned(), id('b')),
                    ]),
                    complete,
                },
            )])
        };
        let current =
            |path: &str, pr_ids: &BTreeMap<u64, PrIds>| web_mark(&mark(path), None, pr_ids).current;
        assert_eq!(current("a.rs", &listed(true)), Some(true));
        assert_eq!(current("b.rs", &listed(true)), Some(false));
        assert_eq!(current("z.rs", &listed(true)), Some(false));
        assert_eq!(current("z.rs", &listed(false)), None);
        assert_eq!(current("a.rs", &BTreeMap::new()), None);
        assert_eq!(web_mark(&mark("a.rs"), None, &listed(true)).pr, Some(30));
    }

    fn wire(state: serde_json::Value, pr: serde_json::Value) -> WireComment {
        serde_json::from_value(
            json!({"id":"7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b","path":"a/b.rs",
            "side":"old","start":3,"end":4,"quote":["x","y"],"text":"why","state":state,
            "created":5,"pr":pr}),
        )
        .unwrap()
    }

    #[test]
    fn a_comment_reads_as_its_status_reply_and_pull_request() {
        let draft = web_comment(&wire(json!({"draft":null}), json!(null)));
        assert_eq!(draft.status, CommentStatus::Draft);
        assert_eq!((draft.reply, draft.pr), (None, None));
        assert_eq!(
            (draft.start, draft.end, draft.side),
            (3, 4, ReviewSide::Old)
        );
        assert_eq!(draft.id, "7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b");
        let sent = web_comment(&wire(json!({"sent":{"at":9}}), json!(null)));
        assert_eq!(sent.status, CommentStatus::Sent);
        let pr = json!({"number":12,"head_branch":"b","head_commit":"a".repeat(40)});
        let answered = web_comment(&wire(
            json!({"reported":{"sent_at":9,"outcome":"answered","reply":"no","first_at":10,
                "last_at":10,"by":"user"}}),
            pr.clone(),
        ));
        assert_eq!(answered.status, CommentStatus::Answered);
        assert_eq!(
            (answered.reply.as_deref(), answered.pr),
            (Some("no"), Some(12))
        );
        let applied = web_comment(&wire(
            json!({"reported":{"sent_at":9,"outcome":"applied","reply":"","first_at":10,
                "last_at":10,"by":"user"}}),
            json!(null),
        ));
        assert_eq!(
            (applied.status, applied.reply),
            (CommentStatus::Applied, None)
        );
    }

    #[test]
    fn an_edit_maps_to_the_daemons_with_its_scope_and_a_bad_id_is_refused() {
        let id = "7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b";
        assert!(matches!(
            wire_edit(&ReviewEdit::ClearSent { pr: Some(4) }),
            Ok(ReviewEditOp::ClearSent {
                scope: Scope::PullRequest(4)
            })
        ));
        assert!(matches!(
            wire_edit(&ReviewEdit::DiscardPending { pr: None }),
            Ok(ReviewEditOp::DiscardPending {
                scope: Scope::WorkingTree
            })
        ));
        assert!(matches!(
            wire_edit(&ReviewEdit::Delete { id: id.to_owned() }),
            Ok(ReviewEditOp::Delete { .. })
        ));
        let zero = wire_edit(&ReviewEdit::ClearSent { pr: Some(0) }).unwrap_err();
        assert_eq!(zero.reason.as_deref(), Some("invalid_input"));
        assert!(wire_edit(&ReviewEdit::DiscardPending { pr: Some(0) }).is_err());
        let bad = wire_edit(&ReviewEdit::Delete {
            id: "nope".to_owned(),
        })
        .unwrap_err();
        assert_eq!(bad.code, ErrorCode::Refused);
        assert_eq!(bad.reason.as_deref(), Some("invalid_input"));
    }
}
