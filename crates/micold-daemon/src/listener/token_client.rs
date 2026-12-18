//! Where the listener gets a daemon's single-use enrolment token: the orchestrator's
//! `POST /listener/v1/enrollment` (contracts/listener-enrollment.md, FR-006). The token is held in
//! memory and written only into the `-enroll` Secret; never logged or put in a status (FR-012).

use futures_util::future::BoxFuture;

/// The orchestrator's answer for one daemon.
#[derive(Clone, PartialEq, Eq)]
pub enum TokenAnswer {
    /// A fresh token (`200`).
    Grant {
        /// The URL the daemon enrols at.
        enroll_url: String,
        /// The orchestrator CA's SHA-256.
        ca_sha256: String,
        /// The single-use token.
        token: String,
    },
    /// The daemon holds a certificate (`409 already_enrolled`): build the pod without enrolment.
    AlreadyEnrolled,
}

impl std::fmt::Debug for TokenAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenAnswer::Grant { enroll_url, .. } => {
                write!(f, "Grant {{ enroll_url: {enroll_url:?}, .. }}")
            }
            TokenAnswer::AlreadyEnrolled => f.write_str("AlreadyEnrolled"),
        }
    }
}

/// The orchestrator could not give a token (unreachable, `404`, `401`, `429`); retried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unavailable;

/// A source of enrolment tokens.
pub trait TokenSource: Send + Sync {
    /// The token for `daemon_id`.
    fn enrollment<'a>(
        &'a self,
        daemon_id: &'a str,
    ) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>>;
}
