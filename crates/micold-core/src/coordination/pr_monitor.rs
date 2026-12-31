//! PR monitors (#2778 M6, FR-070..FR-079, research R15): the pure rules. One monitor per pull
//! request (project, repository, number); the runtime's shared poller reads each open one and
//! [`pr_transitions`] says which events a read gives; [`ready_to_close`] derives the child flag.
//! The store and the poller are in the daemon crate (`orchestrator/pr_watch.rs`).

use super::wake::CoordinatorEvent;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

/// The longest wait between two reads of the same PR, in seconds (R15: a merge shows within 30).
pub const POLL_SECS: u64 = 20;
/// The most PRs one GraphQL request reads (aliases `pr0..pr49`).
pub const PRS_PER_REQUEST: usize = 50;

/// A pull request's state (FR-071).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PrState {
    /// Open, draft or not.
    Open,
    /// Merged.
    Merged,
    /// Closed without merging.
    Closed,
}

/// A pull request's CI (FR-071, FR-078).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "CiState")]
pub enum Ci {
    /// No check at all.
    None,
    /// No failure, at least one check running.
    Pending,
    /// Every check finished without a failure.
    Passing,
    /// At least one check failed.
    Failing,
    /// GitHub could not be read; the record's reason says why.
    Unknown,
}

/// Why a PR could not be read (FR-078): a class, never a secret or a token name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CiReason {
    /// The project has no token for the repository.
    NoToken,
    /// GitHub answered 403 or 404.
    NoAccess,
    /// GitHub refused the token (401).
    TokenRefused,
    /// GitHub's request limit.
    RateLimited,
    /// No answer, or one that cannot be understood.
    Unavailable,
}

macro_rules! texts {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $ty {
            /// The stored text.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
            /// The value `text` stores.
            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

/// A pull request's review decision (FR-071).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "PrReview")]
pub enum Review {
    /// No decision.
    None,
    /// Approved.
    Approved,
    /// Changes were requested.
    ChangesRequested,
}

texts!(PrState { Open => "open", Merged => "merged", Closed => "closed" });
texts!(Ci { None => "none", Pending => "pending", Passing => "passing", Failing => "failing",
    Unknown => "unknown" });
texts!(CiReason { NoToken => "no_token", NoAccess => "no_access", TokenRefused => "token_refused",
    RateLimited => "rate_limited", Unavailable => "unavailable" });
texts!(Review { None => "none", Approved => "approved", ChangesRequested => "changes_requested" });
texts!(PrEvent { CiFailed => "ci_failed", ReviewChanges => "review_changes",
    PrMerged => "pr_merged", PrClosed => "pr_closed", PrUnreadable => "pr_unreadable" });

impl PrEvent {
    /// The type of the event that tells a coordinator of this one. A worker gets [`Self::as_str`].
    pub fn coordinator_event(self) -> CoordinatorEvent {
        match self {
            Self::CiFailed => CoordinatorEvent::CiFailed,
            Self::ReviewChanges => CoordinatorEvent::ReviewChanges,
            Self::PrMerged => CoordinatorEvent::PrMerged,
            Self::PrClosed => CoordinatorEvent::PrClosed,
            Self::PrUnreadable => CoordinatorEvent::PrUnreadable,
        }
    }
}

impl CiReason {
    /// The class of a refusal code of the GitHub reads (`HttpGh::explain`).
    pub fn of_code(code: &str) -> Self {
        match code {
            "no_token" | "token_unsaved" | "token_ambiguous" => Self::NoToken,
            "no_access" => Self::NoAccess,
            "token_refused" => Self::TokenRefused,
            "rate_limited" => Self::RateLimited,
            _ => Self::Unavailable,
        }
    }
}

// Part of the wire types, which platform code may not import from here.
pub use crate::platform::client_api::messages::CheckLink;

/// A review that asks for changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewLink {
    /// GitHub's id.
    pub id: String,
    /// Its page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// What GitHub says about merging a PR into its base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mergeable {
    /// GitHub has not computed it.
    #[default]
    Unknown,
    /// No conflict.
    Mergeable,
    /// It conflicts with its base.
    Conflicting,
}

texts!(Mergeable { Unknown => "unknown", Mergeable => "mergeable", Conflicting => "conflicting" });

/// What the board needs beyond the events of #2778 (#2814, R6).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrDetails {
    /// The failing checks with their pages.
    pub checks: Vec<CheckLink>,
    /// The start of the newest failed check (RFC 3339 in UTC, so it sorts by time); empty when none
    /// failed. The newest of all checks when the failed one is not among those read.
    pub checks_key: String,
    /// A check of the head has no result yet, also beside one that failed.
    pub checks_unfinished: bool,
    /// The newest review that still asks for changes.
    pub changes_review: Option<ReviewLink>,
    /// Whether it conflicts with its base.
    pub mergeable: Mergeable,
    /// GitHub's `mergeStateStatus`, in lower case; empty before a read.
    pub merge_state: String,
    /// It is a draft.
    pub draft: bool,
    /// GitHub waits for a review that a rule of the repository requires.
    pub review_required: bool,
    /// Its base branch; none before a read that names it.
    pub base: Option<String>,
}

/// What the runtime keeps of a monitored PR (FR-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrRecord {
    /// Open, merged or closed.
    pub state: PrState,
    /// The CI of `head`.
    pub ci: Ci,
    /// Why `ci` is unknown.
    pub ci_reason: Option<CiReason>,
    /// The failing checks' names when `ci` is failing.
    pub failing_checks: Vec<String>,
    /// The review decision.
    pub review: Review,
    /// The head commit the record describes.
    pub head: Option<String>,
    /// The PR's page as GitHub reports it.
    pub url: Option<String>,
    /// The last head whose CI was read failing; kept through an unreadable read, so the same
    /// failing head read again after one sends no second `ci_failed` (R15).
    pub failed_head: Option<String>,
    /// What the board needs of it (#2814).
    pub details: PrDetails,
}

impl PrRecord {
    /// A newly registered PR, before any read: open, nothing known.
    pub fn new() -> Self {
        Self {
            state: PrState::Open,
            ci: Ci::None,
            ci_reason: None,
            failing_checks: vec![],
            review: Review::None,
            head: None,
            url: None,
            failed_head: None,
            details: PrDetails::default(),
        }
    }
}

impl Default for PrRecord {
    fn default() -> Self {
        Self::new()
    }
}

/// One read of a PR by the poller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrRead {
    /// What GitHub said.
    Read {
        /// Its state.
        state: PrState,
        /// Its head's CI (never unknown).
        ci: Ci,
        /// The failing checks' names.
        failing_checks: Vec<String>,
        /// The review decision.
        review: Review,
        /// The head commit.
        head: Option<String>,
        /// The head branch.
        branch: Option<String>,
        /// The page.
        url: Option<String>,
        /// What the board needs of it (#2814).
        details: Box<PrDetails>,
    },
    /// GitHub could not be read for it.
    Unreadable(CiReason),
}

/// An event a transition gives (FR-073, FR-078).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrEvent {
    /// CI turned failing for a head commit.
    CiFailed,
    /// The review turned `changes_requested`.
    ReviewChanges,
    /// Merged.
    PrMerged,
    /// Closed unmerged.
    PrClosed,
    /// The read failed for a new reason (coordinator only, FR-078).
    PrUnreadable,
}

impl PrEvent {
    /// Whether the live worker of each linked unit gets a copy (FR-073); the coordinator always
    /// gets one.
    pub fn to_workers(self) -> bool {
        matches!(self, Self::CiFailed | Self::ReviewChanges)
    }
}

/// The record after `read` of a PR whose record was `previous`.
pub fn apply(previous: &PrRecord, read: &PrRead) -> PrRecord {
    match read {
        PrRead::Read {
            state,
            ci,
            failing_checks,
            review,
            head,
            url,
            branch: _,
            details,
        } => {
            let head = head.clone().or_else(|| previous.head.clone());
            PrRecord {
                state: *state,
                ci: *ci,
                ci_reason: None,
                failing_checks: if *ci == Ci::Failing {
                    failing_checks.clone()
                } else {
                    vec![]
                },
                review: *review,
                failed_head: match ci {
                    Ci::Failing => head.clone(),
                    Ci::Unknown => previous.failed_head.clone(),
                    _ => None,
                },
                url: url.clone().or_else(|| previous.url.clone()),
                details: PrDetails {
                    // GitHub computes it later; until then what it said of this head stands.
                    mergeable: match details.mergeable {
                        Mergeable::Unknown if head == previous.head => previous.details.mergeable,
                        read => read,
                    },
                    base: details
                        .base
                        .clone()
                        .or_else(|| previous.details.base.clone()),
                    ..(**details).clone()
                },
                head,
            }
        }
        // What was known stays; only the CI is unknown (FR-078).
        PrRead::Unreadable(reason) => PrRecord {
            ci: Ci::Unknown,
            ci_reason: Some(*reason),
            failing_checks: vec![],
            ..previous.clone()
        },
    }
}

/// The events of the change from `previous` to the record [`apply`] makes of `read` (R15): edges
/// only, so the same failing state read again sends nothing; a new head that fails again does.
pub fn pr_transitions(previous: &PrRecord, read: &PrRead) -> Vec<PrEvent> {
    let next = apply(previous, read);
    let mut events = Vec::new();
    if let PrRead::Unreadable(reason) = read {
        if previous.ci_reason != Some(*reason) {
            events.push(PrEvent::PrUnreadable);
        }
        return events;
    }
    let failed_before = previous.failed_head.is_some() && previous.failed_head == next.head;
    if next.ci == Ci::Failing && !failed_before {
        events.push(PrEvent::CiFailed);
    }
    if next.review == Review::ChangesRequested && previous.review != Review::ChangesRequested {
        events.push(PrEvent::ReviewChanges);
    }
    if next.state != previous.state {
        match next.state {
            PrState::Merged => events.push(PrEvent::PrMerged),
            PrState::Closed => events.push(PrEvent::PrClosed),
            PrState::Open => {}
        }
    }
    events
}

/// Whether a record differs from `previous` in anything the client shows (a `Pr` upsert).
pub fn changed(previous: &PrRecord, next: &PrRecord) -> bool {
    previous != next
}

/// One linked PR of a unit, as [`ready_to_close`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedPr {
    /// The repository's label.
    pub repository: String,
    /// The order it was linked in (larger is later).
    pub linked: i64,
    /// Its record's state.
    pub state: PrState,
}

/// Ready to close (FR-076): the unit is not done, it has a linked PR, and for every repository with
/// one the latest linked PR is merged (a closed PR replaced by a newer one does not count).
pub fn ready_to_close(unit_done: bool, linked: &[LinkedPr]) -> bool {
    if unit_done || linked.is_empty() {
        return false;
    }
    let mut latest: Vec<&LinkedPr> = Vec::new();
    for pr in linked {
        match latest.iter_mut().find(|l| l.repository == pr.repository) {
            Some(l) if l.linked < pr.linked => *l = pr,
            Some(_) => {}
            None => latest.push(pr),
        }
    }
    latest.iter().all(|l| l.state == PrState::Merged)
}

/// The key of an event message (R15): `<type>:<project>/<repository>#<number>:v<version>:<recipient>`.
pub fn event_key(
    event: PrEvent,
    project: &str,
    repository: &str,
    number: u64,
    version: u64,
    recipient: &str,
) -> String {
    format!(
        "{}:{project}/{repository}#{number}:v{version}:{recipient}",
        event.as_str()
    )
}

/// One PR a read asks for: the GitHub repository and the number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrTarget {
    /// Owner.
    pub owner: String,
    /// Repository name.
    pub name: String,
    /// The PR number.
    pub number: u64,
}

/// A JSON string literal of `text` for a GraphQL document.
fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// The batched GraphQL document reading `targets` (at most [`PRS_PER_REQUEST`]), aliased
/// `pr0..prN`, and the `rateLimit` block (R15).
pub fn read_query(targets: &[PrTarget]) -> String {
    let mut doc = String::from("query {");
    for (i, t) in targets.iter().enumerate() {
        doc.push_str(&format!(
            " pr{i}: repository(owner: {}, name: {}) {{ pullRequest(number: {}) {{ state merged \
             url headRefOid headRefName baseRefName reviewDecision isDraft mergeable mergeStateStatus \
             latestOpinionatedReviews(first: 20, writersOnly: true) {{ nodes {{ id state submittedAt url }} }} \
             commits(last: 1) {{ nodes {{ commit {{ \
             statusCheckRollup {{ state contexts(first: 100) {{ totalCount nodes {{ __typename \
             ... on CheckRun {{ name status conclusion detailsUrl startedAt }} \
             ... on StatusContext {{ context state targetUrl createdAt }} \
             }} }} }} }} }} }} }} }}",
            quoted(&t.owner),
            quoted(&t.name),
            t.number
        ));
    }
    doc.push_str(" rateLimit { remaining resetAt } }");
    doc
}

const FAILED_RUNS: [&str; 5] = [
    "FAILURE",
    "CANCELLED",
    "TIMED_OUT",
    "ACTION_REQUIRED",
    "STARTUP_FAILURE",
];

fn text_of(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// What a `statusCheckRollup` says.
struct ChecksRead {
    ci: Ci,
    failing: Vec<CheckLink>,
    /// The newest start of these.
    key: String,
    /// Some check has no result yet.
    unfinished: bool,
}

/// The Actions run a check belongs to; `None` for a commit status or another app's check.
fn run_of(node: &Value) -> Option<u64> {
    let url = node["detailsUrl"].as_str()?;
    let (_, rest) = url.split_once("/actions/runs/")?;
    rest.split('/').next()?.parse().ok()
}

/// The runs a newer one of the same head replaced (#3391): a run with a cancelled check, when a
/// later run reports a check of one of its names. Concurrency cancels such a run, and its checks
/// stay on the head for good: the gate as failed, a matrix job under its unexpanded name.
fn superseded_runs(nodes: &[Value]) -> HashSet<u64> {
    let checks: Vec<(u64, &str, bool)> = nodes
        .iter()
        .filter_map(|n| {
            let cancelled = n["conclusion"].as_str() == Some("CANCELLED");
            Some((run_of(n)?, n["name"].as_str()?, cancelled))
        })
        .collect();
    let replaced = |run: u64| {
        checks.iter().any(|&(newer, name, _)| {
            newer > run && checks.iter().any(|&(r, n, _)| r == run && n == name)
        })
    };
    checks
        .iter()
        .filter(|&&(run, _, cancelled)| cancelled && replaced(run))
        .map(|&(run, _, _)| run)
        .collect()
}

/// The checks of a `statusCheckRollup`. With more checks than the page holds, GitHub's overall state
/// speaks for the rest, so a failure among them is no green.
fn checks_of(rollup: &Value) -> ChecksRead {
    let nodes = rollup["contexts"]["nodes"].as_array();
    let nodes = nodes.map(Vec::as_slice).unwrap_or_default();
    if nodes.is_empty() {
        return ChecksRead {
            ci: Ci::None,
            failing: vec![],
            key: String::new(),
            unfinished: false,
        };
    }
    let start = |n: &Value| text_of(&n["startedAt"]).or_else(|| text_of(&n["createdAt"]));
    let more = rollup["contexts"]["totalCount"]
        .as_u64()
        .is_some_and(|total| total > nodes.len() as u64);
    let rest = rollup["state"].as_str().filter(|_| more);
    let mut failing = Vec::new();
    let mut failed_at = None;
    let mut unfinished = false;
    let superseded = superseded_runs(nodes);
    let current = || {
        let replaced = |n: &&Value| run_of(n).is_some_and(|run| superseded.contains(&run));
        nodes.iter().filter(move |n| !replaced(n))
    };
    for node in current() {
        let known = failing.len();
        if let Some(name) = node["name"].as_str() {
            let conclusion = node["conclusion"].as_str().unwrap_or_default();
            if FAILED_RUNS.contains(&conclusion) {
                failing.push(CheckLink {
                    name: name.to_owned(),
                    url: text_of(&node["detailsUrl"]),
                });
            } else if node["status"].as_str() != Some("COMPLETED") || conclusion.is_empty() {
                unfinished = true;
            }
        } else if let Some(context) = node["context"].as_str() {
            match node["state"].as_str().unwrap_or_default() {
                "FAILURE" | "ERROR" => failing.push(CheckLink {
                    name: context.to_owned(),
                    url: text_of(&node["targetUrl"]),
                }),
                "SUCCESS" => {}
                _ => unfinished = true,
            }
        }
        if failing.len() > known {
            failed_at = failed_at.max(start(node));
        }
    }
    let rest_failed = matches!(rest, Some("FAILURE" | "ERROR"));
    unfinished |= !rest_failed && rest.is_some_and(|state| state != "SUCCESS");
    let ci = if !failing.is_empty() || rest_failed {
        Ci::Failing
    } else if unfinished {
        Ci::Pending
    } else {
        Ci::Passing
    };
    let key = match ci {
        Ci::Failing => failed_at.or_else(|| current().filter_map(start).max()),
        _ => None,
    };
    ChecksRead {
        ci,
        failing,
        key: key.unwrap_or_default(),
        unfinished,
    }
}

/// The newest review that asks for changes, of the latest opinion of each reviewer.
fn changes_review(pr: &Value) -> Option<ReviewLink> {
    pr["latestOpinionatedReviews"]["nodes"]
        .as_array()?
        .iter()
        .filter(|r| r["state"].as_str() == Some("CHANGES_REQUESTED"))
        .max_by_key(|r| r["submittedAt"].as_str().unwrap_or_default())
        .and_then(|r| {
            Some(ReviewLink {
                id: text_of(&r["id"])?,
                url: text_of(&r["url"]),
            })
        })
}

/// The read of alias `pr<i>` in a GraphQL answer `data`; `None` when the PR is not in it (a PR
/// GitHub does not know reads as unavailable).
pub fn parse_read(data: &Value, i: usize) -> PrRead {
    let pr = &data[format!("pr{i}")]["pullRequest"];
    if !pr.is_object() {
        return PrRead::Unreadable(CiReason::NoAccess);
    }
    let state = match (pr["state"].as_str(), pr["merged"].as_bool()) {
        (_, Some(true)) | (Some("MERGED"), _) => PrState::Merged,
        (Some("CLOSED"), _) => PrState::Closed,
        _ => PrState::Open,
    };
    let read = checks_of(&pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]);
    let review = match pr["reviewDecision"].as_str() {
        Some("APPROVED") => Review::Approved,
        Some("CHANGES_REQUESTED") => Review::ChangesRequested,
        _ => Review::None,
    };
    PrRead::Read {
        state,
        ci: read.ci,
        failing_checks: read.failing.iter().map(|c| c.name.clone()).collect(),
        review,
        head: pr["headRefOid"].as_str().map(str::to_owned),
        branch: pr["headRefName"].as_str().map(str::to_owned),
        url: pr["url"].as_str().map(str::to_owned),
        details: Box::new(PrDetails {
            checks: read.failing,
            checks_key: read.key,
            checks_unfinished: read.unfinished,
            changes_review: changes_review(pr),
            mergeable: match pr["mergeable"].as_str() {
                Some("MERGEABLE") => Mergeable::Mergeable,
                Some("CONFLICTING") => Mergeable::Conflicting,
                _ => Mergeable::Unknown,
            },
            merge_state: pr["mergeStateStatus"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase(),
            draft: pr["isDraft"].as_bool().unwrap_or(false),
            review_required: pr["reviewDecision"].as_str() == Some("REVIEW_REQUIRED"),
            base: pr["baseRefName"].as_str().map(str::to_owned),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(state: PrState, ci: Ci, head: &str, review: Review) -> PrRead {
        PrRead::Read {
            state,
            ci,
            failing_checks: if ci == Ci::Failing {
                vec!["build".into()]
            } else {
                vec![]
            },
            review,
            head: Some(head.into()),
            branch: None,
            url: Some("https://github.com/o/r/pull/1".into()),
            details: Box::default(),
        }
    }

    #[test]
    fn pr_transitions_table() {
        use PrEvent::*;
        let open = |ci, head: &str, review| {
            apply(&PrRecord::new(), &read(PrState::Open, ci, head, review))
        };
        let cases: Vec<(&str, PrRecord, PrRead, Vec<PrEvent>)> = vec![
            (
                "first failing read",
                PrRecord::new(),
                read(PrState::Open, Ci::Failing, "a", Review::None),
                vec![CiFailed],
            ),
            (
                "same failing head again",
                open(Ci::Failing, "a", Review::None),
                read(PrState::Open, Ci::Failing, "a", Review::None),
                vec![],
            ),
            (
                "new head fails again",
                open(Ci::Failing, "a", Review::None),
                read(PrState::Open, Ci::Failing, "b", Review::None),
                vec![CiFailed],
            ),
            (
                "passing to failing",
                open(Ci::Passing, "a", Review::None),
                read(PrState::Open, Ci::Failing, "a", Review::None),
                vec![CiFailed],
            ),
            (
                "pending stays quiet",
                open(Ci::Pending, "a", Review::None),
                read(PrState::Open, Ci::Passing, "a", Review::None),
                vec![],
            ),
            (
                "changes requested",
                open(Ci::Passing, "a", Review::None),
                read(PrState::Open, Ci::Passing, "a", Review::ChangesRequested),
                vec![ReviewChanges],
            ),
            (
                "changes requested again",
                open(Ci::Passing, "a", Review::ChangesRequested),
                read(PrState::Open, Ci::Passing, "b", Review::ChangesRequested),
                vec![],
            ),
            (
                "merged",
                open(Ci::Passing, "a", Review::Approved),
                read(PrState::Merged, Ci::Passing, "a", Review::Approved),
                vec![PrMerged],
            ),
            (
                "closed",
                open(Ci::Passing, "a", Review::None),
                read(PrState::Closed, Ci::Passing, "a", Review::None),
                vec![PrClosed],
            ),
            (
                "unreadable once",
                PrRecord::new(),
                PrRead::Unreadable(CiReason::NoToken),
                vec![PrUnreadable],
            ),
            (
                "same reason again",
                apply(&PrRecord::new(), &PrRead::Unreadable(CiReason::NoToken)),
                PrRead::Unreadable(CiReason::NoToken),
                vec![],
            ),
            (
                "new reason",
                apply(&PrRecord::new(), &PrRead::Unreadable(CiReason::NoToken)),
                PrRead::Unreadable(CiReason::RateLimited),
                vec![PrUnreadable],
            ),
            (
                "failing, unreadable, the same head failing again",
                apply(
                    &open(Ci::Failing, "a", Review::None),
                    &PrRead::Unreadable(CiReason::RateLimited),
                ),
                read(PrState::Open, Ci::Failing, "a", Review::None),
                vec![],
            ),
            (
                "failing, unreadable, a new head failing",
                apply(
                    &open(Ci::Failing, "a", Review::None),
                    &PrRead::Unreadable(CiReason::RateLimited),
                ),
                read(PrState::Open, Ci::Failing, "b", Review::None),
                vec![CiFailed],
            ),
            (
                "unreadable sends no failure",
                open(Ci::Passing, "a", Review::None),
                PrRead::Unreadable(CiReason::Unavailable),
                vec![PrUnreadable],
            ),
        ];
        for (name, previous, read, want) in cases {
            assert_eq!(pr_transitions(&previous, &read), want, "{name}");
        }
    }

    #[test]
    fn an_unreadable_read_keeps_what_was_known() {
        let known = apply(
            &PrRecord::new(),
            &read(PrState::Open, Ci::Failing, "a", Review::Approved),
        );
        let next = apply(&known, &PrRead::Unreadable(CiReason::RateLimited));
        assert_eq!(
            (next.ci, next.ci_reason),
            (Ci::Unknown, Some(CiReason::RateLimited))
        );
        assert_eq!(
            (next.head.as_deref(), next.review),
            (Some("a"), Review::Approved)
        );
        assert!(next.failing_checks.is_empty());
        let back = apply(
            &next,
            &read(PrState::Open, Ci::Passing, "a", Review::Approved),
        );
        assert_eq!(back.ci_reason, None);
    }

    #[test]
    fn ready_to_close_table() {
        let pr = |repository: &str, linked, state| LinkedPr {
            repository: repository.into(),
            linked,
            state,
        };
        use PrState::*;
        let cases: Vec<(&str, bool, Vec<LinkedPr>, bool)> = vec![
            ("no PR", false, vec![], false),
            ("one merged", false, vec![pr("api", 1, Merged)], true),
            ("done unit", true, vec![pr("api", 1, Merged)], false),
            ("one open", false, vec![pr("api", 1, Open)], false),
            (
                "closed not replaced",
                false,
                vec![pr("api", 1, Closed)],
                false,
            ),
            (
                "closed then replaced and merged",
                false,
                vec![pr("api", 1, Closed), pr("api", 2, Merged)],
                true,
            ),
            (
                "three repos, one open",
                false,
                vec![
                    pr("api", 1, Merged),
                    pr("web", 2, Merged),
                    pr("ops", 3, Open),
                ],
                false,
            ),
            (
                "three repos, all merged",
                false,
                vec![
                    pr("api", 1, Merged),
                    pr("web", 2, Merged),
                    pr("ops", 3, Merged),
                ],
                true,
            ),
            (
                "merged then a newer open",
                false,
                vec![pr("api", 2, Open), pr("api", 1, Merged)],
                false,
            ),
        ];
        for (name, done, linked, want) in cases {
            assert_eq!(ready_to_close(done, &linked), want, "{name}");
        }
    }

    #[test]
    fn workers_get_failures_and_review_changes_only() {
        let to: Vec<bool> = [
            PrEvent::CiFailed,
            PrEvent::ReviewChanges,
            PrEvent::PrMerged,
            PrEvent::PrClosed,
            PrEvent::PrUnreadable,
        ]
        .iter()
        .map(|e| e.to_workers())
        .collect();
        assert_eq!(to, [true, true, false, false, false]);
    }

    #[test]
    fn event_key_names_type_pr_version_and_recipient() {
        assert_eq!(
            event_key(PrEvent::CiFailed, "local:p", "api", 12, 3, "coordinator"),
            "ci_failed:local:p/api#12:v3:coordinator"
        );
    }

    #[test]
    fn texts_round_trip_and_reasons_classify() {
        for s in ["open", "merged", "closed"] {
            assert_eq!(PrState::parse(s).map(PrState::as_str), Some(s));
        }
        for s in ["none", "pending", "passing", "failing", "unknown"] {
            assert_eq!(Ci::parse(s).map(Ci::as_str), Some(s));
        }
        assert_eq!(CiReason::of_code("rate_limited"), CiReason::RateLimited);
        assert_eq!(CiReason::of_code("no_token"), CiReason::NoToken);
        assert_eq!(CiReason::of_code("boom"), CiReason::Unavailable);
        assert_eq!(PrEvent::parse("pr_unreadable"), Some(PrEvent::PrUnreadable));
    }

    #[test]
    fn a_graphql_answer_reads_state_checks_and_review() {
        let data = serde_json::json!({
            "pr0": {"pullRequest": {"state": "OPEN", "merged": false, "url": "u", "headRefOid": "h1",
                "headRefName": "one", "reviewDecision": "CHANGES_REQUESTED",
                "commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": [
                    {"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "FAILURE"},
                    {"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS"},
                    {"__typename": "StatusContext", "context": "ci/x", "state": "PENDING"}]}}}}]}}},
            "pr1": {"pullRequest": {"state": "MERGED", "merged": true, "headRefOid": "h2",
                "commits": {"nodes": []}}},
            "pr2": {"pullRequest": null}
        });
        let PrRead::Read { details, .. } = parse_read(&data, 0) else {
            panic!("read")
        };
        assert_eq!(
            parse_read(&data, 0),
            PrRead::Read {
                state: PrState::Open,
                ci: Ci::Failing,
                failing_checks: vec!["build".into()],
                review: Review::ChangesRequested,
                head: Some("h1".into()),
                branch: Some("one".into()),
                url: Some("u".into()),
                details
            }
        );
        let PrRead::Read { state, ci, .. } = parse_read(&data, 1) else {
            panic!("read")
        };
        assert_eq!((state, ci), (PrState::Merged, Ci::None));
        assert_eq!(parse_read(&data, 2), PrRead::Unreadable(CiReason::NoAccess));
        let q = read_query(&[PrTarget {
            owner: "o".into(),
            name: "r".into(),
            number: 7,
        }]);
        assert!(q.contains("pr0: repository(owner: \"o\", name: \"r\") { pullRequest(number: 7)"));
        assert!(q.contains("rateLimit"));
    }

    /// An answer for one open PR at `h1` with the fields of `more`.
    fn answer(more: Value, rollup: Value) -> Value {
        let mut pr = serde_json::json!({"state": "OPEN", "merged": false, "url": "u",
            "headRefOid": "h1", "commits": {"nodes": [{"commit": {"statusCheckRollup": rollup}}]}});
        for (k, v) in more.as_object().into_iter().flatten() {
            pr[k] = v.clone();
        }
        serde_json::json!({ "pr0": { "pullRequest": pr } })
    }

    fn details_of(data: &Value) -> (Ci, PrDetails) {
        match parse_read(data, 0) {
            PrRead::Read { ci, details, .. } => (ci, *details),
            PrRead::Unreadable(r) => panic!("unreadable: {r:?}"),
        }
    }

    #[test]
    fn failing_checks_have_links_and_the_newest_failed_start_is_the_key() {
        let data = answer(
            serde_json::json!({"isDraft": true, "mergeStateStatus": "BLOCKED"}),
            serde_json::json!({"state": "FAILURE", "contexts": {"totalCount": 4, "nodes": [
                {"__typename": "CheckRun", "name": "build", "status": "COMPLETED",
                 "conclusion": "FAILURE", "detailsUrl": "https://ci/1", "startedAt": "2026-12-01T10:00:00Z"},
                {"__typename": "CheckRun", "name": "lint", "status": "COMPLETED",
                 "conclusion": "SUCCESS", "detailsUrl": "https://ci/2", "startedAt": "2026-12-01T10:05:00Z"},
                {"__typename": "CheckRun", "name": "queued", "status": "QUEUED",
                 "conclusion": null, "startedAt": null},
                {"__typename": "StatusContext", "context": "ci/x", "state": "ERROR",
                 "targetUrl": null, "createdAt": "2026-12-01T10:03:00Z"}]}}),
        );
        let (ci, d) = details_of(&data);
        assert_eq!(ci, Ci::Failing);
        assert_eq!(
            d.checks,
            [
                CheckLink {
                    name: "build".into(),
                    url: Some("https://ci/1".into())
                },
                CheckLink {
                    name: "ci/x".into(),
                    url: None
                }
            ]
        );
        assert_eq!(
            d.checks_key, "2026-12-01T10:03:00Z",
            "a job that starts later is no new failure"
        );
        assert!(d.checks_unfinished, "`queued` has no result yet");
        assert_eq!((d.draft, d.merge_state.as_str()), (true, "blocked"));
    }

    /// A check of Actions run `run`, `conclusion` empty while it runs.
    fn run_check(run: u64, name: &str, conclusion: &str) -> Value {
        let status = if conclusion.is_empty() {
            "IN_PROGRESS"
        } else {
            "COMPLETED"
        };
        serde_json::json!({"__typename": "CheckRun", "name": name, "status": status,
            "conclusion": conclusion, "startedAt": "2026-12-01T10:00:00Z",
            "detailsUrl": format!("https://github.com/o/r/actions/runs/{run}/job/1")})
    }

    #[test]
    fn a_cancelled_run_that_a_newer_one_replaced_is_ignored() {
        let of = |nodes: Vec<Value>| {
            let contexts = serde_json::json!({"totalCount": nodes.len(), "nodes": nodes});
            let rollup = serde_json::json!({"state": "FAILURE", "contexts": contexts});
            let (ci, d) = details_of(&answer(Value::Null, rollup));
            let names: Vec<String> = d.checks.into_iter().map(|c| c.name).collect();
            (ci, names)
        };
        // Run 9 was cancelled at once: its gate failed and its matrix never expanded.
        let old = || {
            vec![
                run_check(9, "classify change", "CANCELLED"),
                run_check(9, "test (${{ matrix.os }})", "CANCELLED"),
                run_check(9, "ci complete", "FAILURE"),
            ]
        };
        let with = |newer: Vec<Value>| of([old(), newer].concat());

        let running = with(vec![run_check(10, "classify change", "")]);
        assert_eq!(running, (Ci::Pending, vec![]));
        let green = with(vec![
            run_check(10, "classify change", "SUCCESS"),
            run_check(10, "test (ubuntu)", "SUCCESS"),
            run_check(10, "ci complete", "SUCCESS"),
        ]);
        assert_eq!(green, (Ci::Passing, vec![]));
        let red = with(vec![run_check(10, "classify change", "FAILURE")]);
        assert_eq!(red, (Ci::Failing, vec!["classify change".into()]));

        assert_eq!(of(old()).0, Ci::Failing, "nothing replaced it");
        let other = with(vec![run_check(10, "another workflow", "SUCCESS")]);
        assert_eq!(other.0, Ci::Failing, "that run replaces nothing");
        let failed = of(vec![
            run_check(9, "ci complete", "FAILURE"),
            run_check(10, "ci complete", "SUCCESS"),
        ]);
        assert_eq!(failed.0, Ci::Failing, "run 9 was not cancelled");
    }

    #[test]
    fn the_newest_standing_change_request_counts() {
        let review = |id: &str, state: &str, at: &str| serde_json::json!({"id": id, "state": state, "submittedAt": at, "url": format!("r/{id}")});
        let of = |nodes: Vec<Value>| {
            let more = serde_json::json!({"latestOpinionatedReviews": {"nodes": nodes}});
            details_of(&answer(more, Value::Null))
                .1
                .changes_review
                .map(|r| r.id)
        };
        let (old, new) = ("2026-12-01T10:00:00Z", "2026-12-02T10:00:00Z");
        assert_eq!(of(vec![]), None);
        assert_eq!(of(vec![review("a", "APPROVED", new)]), None);
        assert_eq!(of(vec![review("a", "DISMISSED", new)]), None);
        assert_eq!(
            of(vec![
                review("b", "CHANGES_REQUESTED", new),
                review("a", "CHANGES_REQUESTED", old)
            ]),
            Some("b".into())
        );
        assert_eq!(
            of(vec![
                review("b", "APPROVED", new),
                review("a", "CHANGES_REQUESTED", old)
            ]),
            Some("a".into()),
            "the approval of one reviewer does not lift the request of another"
        );
    }

    #[test]
    fn an_unknown_mergeable_changes_nothing_for_the_same_head() {
        let of = |text: &str, head: &str| {
            let mut data = answer(serde_json::json!({ "mergeable": text }), Value::Null);
            data["pr0"]["pullRequest"]["headRefOid"] = head.into();
            parse_read(&data, 0)
        };
        let conflict = apply(&PrRecord::new(), &of("CONFLICTING", "h1"));
        assert_eq!(conflict.details.mergeable, Mergeable::Conflicting);
        let same = apply(&conflict, &of("UNKNOWN", "h1"));
        assert_eq!(same.details.mergeable, Mergeable::Conflicting);
        let clean = apply(&conflict, &of("MERGEABLE", "h1"));
        assert_eq!(clean.details.mergeable, Mergeable::Mergeable);
        let pushed = apply(&conflict, &of("UNKNOWN", "h2"));
        assert_eq!(
            pushed.details.mergeable,
            Mergeable::Unknown,
            "nothing is known of h2"
        );
    }

    #[test]
    fn a_read_names_the_base_branch_and_one_without_it_keeps_the_known_one() {
        let of = |more: Value| parse_read(&answer(more, Value::Null), 0);
        assert_eq!(PrRecord::new().details.base, None, "nothing was read yet");
        let known = apply(
            &PrRecord::new(),
            &of(serde_json::json!({ "baseRefName": "release/2" })),
        );
        assert_eq!(known.details.base.as_deref(), Some("release/2"));
        let silent = apply(&known, &of(Value::Null));
        assert_eq!(silent.details.base.as_deref(), Some("release/2"));
        let moved = apply(&known, &of(serde_json::json!({ "baseRefName": "main" })));
        assert_eq!(moved.details.base.as_deref(), Some("main"));
    }

    #[test]
    fn a_failure_past_the_first_page_of_checks_is_not_green() {
        let of = |total: u64, state: &str| {
            details_of(&answer(
                Value::Null,
                serde_json::json!({"state": state, "contexts": {"totalCount": total, "nodes": [
                    {"__typename": "CheckRun", "name": "a", "status": "COMPLETED", "conclusion": "SUCCESS"}]}}),
            ))
            .0
        };
        let unfinished = |checks: Value| {
            let count = checks.as_array().map_or(0, Vec::len);
            let contexts = serde_json::json!({"totalCount": count, "nodes": checks});
            let rollup = serde_json::json!({"state": "FAILURE", "contexts": contexts});
            details_of(&answer(Value::Null, rollup)).1.checks_unfinished
        };
        let failed = serde_json::json!({"context": "a", "state": "FAILURE"});
        assert!(!unfinished(serde_json::json!([failed])));
        assert!(unfinished(
            serde_json::json!([failed, {"context": "b", "state": "PENDING"}])
        ));
        assert_eq!(of(101, "FAILURE"), Ci::Failing);
        assert_eq!(of(101, "ERROR"), Ci::Failing);
        assert_eq!(of(101, "PENDING"), Ci::Pending);
        assert_eq!(of(101, "SUCCESS"), Ci::Passing);
        assert_eq!(
            of(1, "FAILURE"),
            Ci::Passing,
            "one page is judged by its checks"
        );
    }

    #[test]
    fn a_failure_that_is_on_no_page_has_the_newest_start_as_its_key() {
        let key = |state: &str| {
            details_of(&answer(
                Value::Null,
                serde_json::json!({"state": state, "contexts": {"totalCount": 101, "nodes": [
                    {"__typename": "CheckRun", "name": "a", "status": "COMPLETED",
                     "conclusion": "SUCCESS", "startedAt": "2026-12-01T10:00:00Z"}]}}),
            ))
            .1
            .checks_key
        };
        assert_eq!(key("FAILURE"), "2026-12-01T10:00:00Z");
        assert_eq!(key("SUCCESS"), "", "nothing failed");
    }

    #[test]
    fn an_unreadable_read_keeps_the_details() {
        let data = answer(
            serde_json::json!({"mergeable": "CONFLICTING"}),
            serde_json::json!({"contexts": {"nodes": [{"name": "a", "status": "COMPLETED",
                "conclusion": "FAILURE", "startedAt": "2026-12-01T10:00:00Z"}]}}),
        );
        let known = apply(&PrRecord::new(), &parse_read(&data, 0));
        assert_eq!(known.details.checks_key, "2026-12-01T10:00:00Z");
        let next = apply(&known, &PrRead::Unreadable(CiReason::RateLimited));
        assert_eq!(next.details, known.details);
    }

    #[test]
    fn one_document_asks_for_everything_of_every_pr() {
        let target = |number| PrTarget {
            owner: "o".into(),
            name: "r".into(),
            number,
        };
        let q = read_query(&[target(7), target(8)]);
        for field in [
            "detailsUrl",
            "startedAt",
            "targetUrl",
            "createdAt",
            "totalCount",
            "latestOpinionatedReviews",
            "mergeable",
            "mergeStateStatus",
            "isDraft",
            "headRefName",
            "baseRefName",
        ] {
            assert_eq!(q.matches(field).count(), 2, "{field}: {q}");
        }
        // Without it a reader of a public repository could send an item back.
        assert_eq!(q.matches("writersOnly: true").count(), 2, "{q}");
        assert_eq!(q.matches("query").count(), 1);
    }
}
