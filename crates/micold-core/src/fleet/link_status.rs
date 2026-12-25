//! The `status.json` a daemon writes beside its lock file, and the `link` object inside it
//! (feature 489, #1725). Moved out of `ssh::status` (feature 2492, K2): the orchestrator link
//! reports through it when `ssh` is removed; the old path re-exports it.

use serde::{Deserialize, Serialize};

use crate::fleet::dial::LinkStatus;

/// The shape version of `RemoteStatus`; a reader that meets another one believes nothing of it.
pub const STATUS_VERSION: u32 = 1;
/// The file's name, beside the daemon's lock file.
pub const STATUS_FILE: &str = "status.json";

/// The `link` object of `status.json`: `{ "state", "since", "detail" }`. `state` is a word, not
/// an enum, so a reader meets a newer build's state without refusing the whole file (and with it
/// the replace offer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkStatusReport {
    /// [`LinkStatus::word`]: `not-linked`, `linking`, `linked` or `refused-<reason>`.
    pub state: String,
    /// When the link entered this state, in Unix seconds.
    pub since: u64,
    /// The orchestrator's refusal sentence; empty for every other state.
    pub detail: String,
    /// The carrier: `unix` or `tls-websocket` (#1730); absent in a file an older build wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<String>,
    /// A TLS failure's reason word (`expired`, `unknown-ca`, `hostname-mismatch`, `revoked`, ...)
    /// beside the state `tls-failed` (#1730, FR-011).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl LinkStatusReport {
    /// The report of `status`, entered at `since`, with the orchestrator's `detail`.
    pub fn new(status: &LinkStatus, since: u64, detail: &str) -> Self {
        Self {
            state: status.word().to_owned(),
            since,
            detail: detail.to_owned(),
            carrier: None,
            reason: status.reason().map(str::to_owned),
        }
    }

    /// The report naming its `carrier`.
    pub fn on(self, carrier: &str) -> Self {
        Self {
            carrier: Some(carrier.to_owned()),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_status_reports_its_state_word() {
        use crate::fleet::announce::RefuseReason;
        use crate::fleet::dial::LinkStatus;
        let report = LinkStatusReport::new(
            &LinkStatus::Refused(RefuseReason::AlreadyLinked),
            7,
            "a link for daemon hostbox is already open",
        );
        assert_eq!(report.state, "refused-already-linked");
        assert_eq!(
            (report.since, report.detail.as_str()),
            (7, "a link for daemon hostbox is already open")
        );
        let states: Vec<_> = [
            LinkStatus::NotLinked,
            LinkStatus::Linking,
            LinkStatus::Linked,
            LinkStatus::Refused(RefuseReason::VersionMismatch),
            LinkStatus::HelloRefused("no".into()),
        ]
        .iter()
        .map(|s| LinkStatusReport::new(s, 0, "").state)
        .collect();
        assert_eq!(
            states,
            [
                "not-linked",
                "linking",
                "linked",
                "refused-version-mismatch",
                "refused-hello"
            ]
        );
    }

    #[test]
    fn a_tls_failure_reports_its_carrier_and_reason() {
        use crate::fleet::dial::{LinkStatus, TlsFailure};
        let report = LinkStatusReport::new(&LinkStatus::TlsFailed(TlsFailure::Expired), 3, "")
            .on("tls-websocket");
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["state"], "tls-failed");
        assert_eq!(value["reason"], "expired");
        assert_eq!(value["carrier"], "tls-websocket");
        let plain =
            serde_json::to_value(LinkStatusReport::new(&LinkStatus::Linked, 3, "")).unwrap();
        assert!(plain.get("reason").is_none() && plain.get("carrier").is_none());
    }
}
