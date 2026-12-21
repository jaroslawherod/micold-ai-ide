//! PR monitors (#2778 M6, FR-070..FR-079, research R15): the pure rules. One monitor per pull
//! request (project, repository, number); the runtime's shared poller reads each open one and
//! [`pr_transitions`] says which events a read gives; [`ready_to_close`] derives the child flag.
//! The store and the poller are in the daemon crate (`orchestrator/pr_watch.rs`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

texts!(PrState { Open => "open", Merged => "merged", Closed => "closed" });
texts!(Ci { None => "none", Pending => "pending", Passing => "passing", Failing => "failing",
    Unknown => "unknown" });
texts!(CiReason { NoToken => "no_token", NoAccess => "no_access", TokenRefused => "token_refused",
    RateLimited => "rate_limited", Unavailable => "unavailable" });
texts!(Review { None => "none", Approved => "approved", ChangesRequested => "changes_requested" });
texts!(PrEvent { CiFailed => "ci_failed", ReviewChanges => "review_changes",
    PrMerged => "pr_merged", PrClosed => "pr_closed", PrUnreadable => "pr_unreadable" });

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
        /// The page.
        url: Option<String>,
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
                head,
                url: url.clone().or_else(|| previous.url.clone()),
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
             url headRefOid reviewDecision commits(last: 1) {{ nodes {{ commit {{ \
             statusCheckRollup {{ contexts(first: 100) {{ nodes {{ __typename \
             ... on CheckRun {{ name status conclusion }} \
             ... on StatusContext {{ context state }} }} }} }} }} }} }} }} }}",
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

/// The CI and failing names of a `contexts.nodes` list.
fn checks_of(nodes: &[Value]) -> (Ci, Vec<String>) {
    if nodes.is_empty() {
        return (Ci::None, vec![]);
    }
    let mut failing = Vec::new();
    let mut unfinished = false;
    for node in nodes {
        if let Some(name) = node["name"].as_str() {
            let conclusion = node["conclusion"].as_str().unwrap_or_default();
            if FAILED_RUNS.contains(&conclusion) {
                failing.push(name.to_owned());
            } else if node["status"].as_str() != Some("COMPLETED") || conclusion.is_empty() {
                unfinished = true;
            }
        } else if let Some(context) = node["context"].as_str() {
            match node["state"].as_str().unwrap_or_default() {
                "FAILURE" | "ERROR" => failing.push(context.to_owned()),
                "SUCCESS" => {}
                _ => unfinished = true,
            }
        }
    }
    let ci = if !failing.is_empty() {
        Ci::Failing
    } else if unfinished {
        Ci::Pending
    } else {
        Ci::Passing
    };
    (ci, failing)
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
    let nodes = pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let (ci, failing_checks) = checks_of(&nodes);
    let review = match pr["reviewDecision"].as_str() {
        Some("APPROVED") => Review::Approved,
        Some("CHANGES_REQUESTED") => Review::ChangesRequested,
        _ => Review::None,
    };
    PrRead::Read {
        state,
        ci,
        failing_checks,
        review,
        head: pr["headRefOid"].as_str().map(str::to_owned),
        url: pr["url"].as_str().map(str::to_owned),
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
            url: Some("https://github.com/o/r/pull/1".into()),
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
                "reviewDecision": "CHANGES_REQUESTED",
                "commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": [
                    {"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "FAILURE"},
                    {"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS"},
                    {"__typename": "StatusContext", "context": "ci/x", "state": "PENDING"}]}}}}]}}},
            "pr1": {"pullRequest": {"state": "MERGED", "merged": true, "headRefOid": "h2",
                "commits": {"nodes": []}}},
            "pr2": {"pullRequest": null}
        });
        assert_eq!(
            parse_read(&data, 0),
            PrRead::Read {
                state: PrState::Open,
                ci: Ci::Failing,
                failing_checks: vec!["build".into()],
                review: Review::ChangesRequested,
                head: Some("h1".into()),
                url: Some("u".into())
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
}
