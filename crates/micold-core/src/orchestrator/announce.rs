//! The link preamble (contracts/link.md): a version-stable JSON announcement, the orchestrator's
//! verdict and the listing query. Outside the schema hash and additive-only (`#[serde(default)]`
//! on every field added later), so a daemon of any older protocol can be read and answered.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::daemon_config::Kind;
use crate::protocol::routing::WireDaemonId;

/// The largest preamble frame, in bytes.
pub const MAX_PREAMBLE_FRAME: usize = 64 * 1024;

/// The announcement format this build writes and reads.
pub const ANNOUNCEMENT_FORMAT: u32 = 1;

fn current_format() -> u32 {
    ANNOUNCEMENT_FORMAT
}

/// What a daemon says about itself when it opens a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkAnnouncement {
    /// The announcement format; `1` when absent.
    #[serde(default = "current_format")]
    pub format: u32,
    /// The daemon's id, validated at decode.
    pub id: WireDaemonId,
    /// Host, ssh, container or kubernetes.
    pub kind: Kind,
    /// Display name; blank falls back to the id in the record.
    #[serde(default)]
    pub name: String,
    /// The daemon's protocol version.
    pub protocol_version: u32,
    /// Opaque capabilities.
    #[serde(default)]
    pub capabilities: BTreeSet<String>,
    /// The tenant, when the daemon has one.
    #[serde(default)]
    pub tenant: Option<String>,
    /// The conns the daemon kept from its lost link, to resume (#1730 FR-007).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub streams: Vec<crate::orchestrator::resume::ConnPosition>,
    /// A fresh id per daemon process (#2126): a changed value tells the orchestrator the daemon
    /// restarted and holds nothing of its earlier tasks. Absent from an older daemon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_id: Option<String>,
    /// The identities of the daemon's projects (#1727): lets the orchestrator name the daemons of a
    /// project, offline ones too. Absent from an older daemon.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_identities: Vec<crate::project_identity::ProjectIdentity>,
    /// The daemon's `[mcp] hide_from_other_daemons` is on (#1727, FR-007): agents of other daemons
    /// are not shown its sessions. Absent (false) from an older daemon.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden_from_peers: bool,
}

/// Why the orchestrator refused a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefuseReason {
    /// The daemon speaks another protocol version.
    VersionMismatch,
    /// Another link for the same id is live or reserved.
    AlreadyLinked,
    /// The client certificate names no usable identity (#1730, FR-003).
    CertificateIdentity,
    /// The announced daemon id is not the certificate's (#1730, FR-003).
    IdentityMismatch,
    /// The announced tenant is not the certificate's (#1730, FR-003).
    TenantMismatch,
    /// The daemon, or the certificate it presented, is revoked (#1729 FR-014, #1730 FR-009).
    Revoked,
    /// The certificate, or its proof, was refused; or an enrolled id came without one (FR-016).
    BadCertificate,
    /// An edge announced as a daemon, or a daemon as an edge (#2051, contracts/edge-mcp-link.md).
    KindMismatch,
    /// An `edge-mcp` link whose id names no `Edge` of the control site (#2051, FR-012).
    CertificateNotEnrolled,
    /// An edge link of that name is already live (#2051, FR-012).
    DuplicateName,
}

impl RefuseReason {
    /// The reason's word, as `status.json` and the log show it.
    pub fn word(self) -> &'static str {
        match self {
            Self::VersionMismatch => "version-mismatch",
            Self::AlreadyLinked => "already-linked",
            Self::CertificateIdentity => "certificate-identity",
            Self::IdentityMismatch => "identity-mismatch",
            Self::TenantMismatch => "tenant-mismatch",
            Self::Revoked => "revoked",
            Self::BadCertificate => "certificate",
            Self::KindMismatch => "kind-mismatch",
            Self::CertificateNotEnrolled => "certificate-not-enrolled",
            Self::DuplicateName => "duplicate-name",
        }
    }
}

/// The sentence a refusal carries: a version mismatch names both numbers.
pub fn refusal_message(
    reason: RefuseReason,
    id: &WireDaemonId,
    daemon_version: u32,
    orchestrator_version: u32,
) -> String {
    match reason {
        RefuseReason::AlreadyLinked => format!("a link for daemon {id} is already open"),
        // The certificate refusals carry their own sentence (`cert_identity::CertificateRefusal`).
        RefuseReason::CertificateIdentity
        | RefuseReason::IdentityMismatch
        | RefuseReason::TenantMismatch => format!("daemon {id}'s certificate was refused"),
        RefuseReason::Revoked => {
            format!("daemon {id} is revoked; enroll it again with a new token")
        }
        RefuseReason::BadCertificate => {
            format!("daemon {id} did not present a certificate this orchestrator accepts")
        }
        RefuseReason::KindMismatch => {
            format!(
                "{id} is an edge and a daemon at once: an edge announces edge-mcp, a daemon never"
            )
        }
        RefuseReason::CertificateNotEnrolled => {
            format!("{id} names no Edge on this control site; create the Edge first")
        }
        RefuseReason::DuplicateName => format!("a link for edge {id} is already open"),
        RefuseReason::VersionMismatch => format!(
            "daemon {id} speaks protocol version {daemon_version}; this orchestrator speaks \
             {orchestrator_version}"
        ),
    }
}

/// The orchestrator's answer to an announcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum LinkVerdict {
    /// Go on with `Hello`. `capabilities` names what this orchestrator takes (#2126, research D7:
    /// `migration/1`); an older orchestrator's `{"verdict":"accepted"}` decodes as none.
    Accepted {
        /// The orchestrator's capabilities.
        #[serde(default)]
        capabilities: BTreeSet<String>,
    },
    /// Refused; the orchestrator closes after writing this.
    Refused {
        /// Why.
        reason: RefuseReason,
        /// The orchestrator's protocol version.
        orchestrator_version: u32,
        /// The version the daemon announced.
        daemon_version: u32,
        /// A sentence for the log or the user, naming both versions on a mismatch.
        message: String,
    },
}

/// The capability a daemon announces when it holds an enrolled certificate: the orchestrator then
/// challenges it before the verdict, and it may renew over the link (#1729, contracts/link-renew.md).
pub const CERT_RENEW_CAPABILITY: &str = "cert-renew";

/// The capability an edge announces (#2051, contracts/edge-mcp-link.md). Informational: the
/// orchestrator routes by whether an `Edge` of the announced id exists, never by this alone.
pub const EDGE_MCP: &str = "edge-mcp";

/// `CertChallenge`, sent before the verdict to a daemon announcing [`CERT_RENEW_CAPABILITY`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertChallenge {
    /// The 32-byte nonce, lower-case hex.
    pub nonce: String,
    /// The orchestrator the proof is bound to: its CA's SHA-256 fingerprint.
    pub orchestrator_id: String,
}

/// `CertProof`: the daemon's certificate and its signature over the challenge (R12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertProof {
    /// The daemon's certificate, PEM.
    pub cert_pem: String,
    /// The signature over `proof_message(nonce, orchestrator_id)`, base64.
    pub signature: String,
}

/// A certificate frame of the preamble, `{"cert_challenge": {..}}` or `{"cert_proof": {..}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CertFrame {
    /// Orchestrator to daemon.
    CertChallenge(CertChallenge),
    /// Daemon to orchestrator.
    CertProof(CertProof),
}

/// The listing request: a stable JSON frame, `{ "query": "list" }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "query", rename_all = "snake_case")]
pub enum LinkQuery {
    /// List every daemon.
    List,
}

/// What a connection's first frame is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstFrame {
    /// A daemon opening a link.
    Announcement(LinkAnnouncement),
    /// A listing request.
    Query(LinkQuery),
}

/// Why a first frame was refused; the connection is closed with no verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Larger than [`MAX_PREAMBLE_FRAME`].
    TooLarge(usize),
    /// Neither a valid announcement nor a query (malformed JSON, invalid id, unknown query).
    Invalid(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(len) => {
                write!(f, "preamble of {len} bytes exceeds {MAX_PREAMBLE_FRAME}")
            }
            Self::Invalid(why) => write!(f, "invalid link preamble: {why}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// The body of an announcement's preamble frame (the inverse of [`decode_first_frame`]): the JSON
/// a daemon writes first when it dials the orchestrator (#1725).
pub fn encode_announcement(announcement: &LinkAnnouncement) -> Vec<u8> {
    // A struct of strings, numbers and a set of strings: serialising it cannot fail.
    serde_json::to_vec(announcement).expect("a link announcement serialises")
}

/// Decode a connection's first frame body.
pub fn decode_first_frame(body: &[u8]) -> Result<FirstFrame, DecodeError> {
    if body.len() > MAX_PREAMBLE_FRAME {
        return Err(DecodeError::TooLarge(body.len()));
    }
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| DecodeError::Invalid(e.to_string()))?;
    // A query carries `query`, an announcement never does: tell them apart before decoding, so
    // the error of the wrong shape is not reported for the right one.
    if value.get("query").is_some() {
        return serde_json::from_value(value)
            .map(FirstFrame::Query)
            .map_err(|e| DecodeError::Invalid(e.to_string()));
    }
    serde_json::from_value(value)
        .map(FirstFrame::Announcement)
        .map_err(|e| DecodeError::Invalid(e.to_string()))
}

#[cfg(test)]
mod tests {

    use super::*;

    const OLD: &str = r#"{"format":1,"id":"box","kind":"container","name":"Box","protocol_version":70,
        "capabilities":["b","a"],"tenant":"acme"}"#;

    fn announcement(json: &str) -> Result<LinkAnnouncement, DecodeError> {
        match decode_first_frame(json.as_bytes())? {
            FirstFrame::Announcement(a) => Ok(a),
            FirstFrame::Query(q) => panic!("a query: {q:?}"),
        }
    }

    #[test]
    fn an_encoded_announcement_decodes_to_the_same_announcement() {
        let original = announcement(OLD).unwrap();
        let bytes = encode_announcement(&original);
        assert_eq!(
            announcement(std::str::from_utf8(&bytes).unwrap()).unwrap(),
            original
        );
        let bare = LinkAnnouncement {
            tenant: None,
            capabilities: BTreeSet::new(),
            name: String::new(),
            ..original
        };
        let bytes = encode_announcement(&bare);
        assert_eq!(
            announcement(std::str::from_utf8(&bytes).unwrap()).unwrap(),
            bare
        );
    }

    #[test]
    fn project_identities_ride_the_announcement_and_default_to_empty() {
        let identity =
            crate::project_identity::ProjectIdentity::new("remote:github.com/o/r").unwrap();
        let with = LinkAnnouncement {
            project_identities: vec![identity.clone()],
            ..announcement(OLD).unwrap()
        };
        let bytes = encode_announcement(&with);
        assert_eq!(
            announcement(std::str::from_utf8(&bytes).unwrap())
                .unwrap()
                .project_identities,
            vec![identity]
        );
        assert!(announcement(OLD).unwrap().project_identities.is_empty());
        let bare = encode_announcement(&announcement(OLD).unwrap());
        assert!(!std::str::from_utf8(&bare)
            .unwrap()
            .contains("project_identities"));
    }

    #[test]
    fn hidden_from_peers_rides_the_announcement_and_defaults_to_false() {
        let hidden = LinkAnnouncement {
            hidden_from_peers: true,
            ..announcement(OLD).unwrap()
        };
        let text = encode_announcement(&hidden);
        let text = std::str::from_utf8(&text).unwrap();
        assert!(announcement(text).unwrap().hidden_from_peers);
        assert!(!announcement(OLD).unwrap().hidden_from_peers);
        let bare = encode_announcement(&announcement(OLD).unwrap());
        assert!(!std::str::from_utf8(&bare)
            .unwrap()
            .contains("hidden_from_peers"));
    }

    #[test]
    fn parked_streams_ride_the_announcement_and_default_to_none() {
        use crate::orchestrator::resume::ConnPosition;
        use crate::protocol::routing::ConnectionId;
        let with = LinkAnnouncement {
            streams: vec![ConnPosition {
                conn: ConnectionId(7),
                oldest_seq: 3,
                next_seq: 9,
                inbound_last: 4,
                ended: true,
            }],
            ..announcement(OLD).unwrap()
        };
        let bytes = encode_announcement(&with);
        assert_eq!(
            announcement(std::str::from_utf8(&bytes).unwrap()).unwrap(),
            with
        );
        assert!(announcement(OLD).unwrap().streams.is_empty());
    }

    #[test]
    fn an_old_announcement_still_decodes() {
        let a = announcement(OLD).unwrap();
        assert_eq!(a.id.as_str(), "box");
        assert_eq!(a.kind, Kind::Container);
        assert_eq!(a.protocol_version, 70);
        assert_eq!(a.capabilities.iter().collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(a.tenant.as_deref(), Some("acme"));
    }

    #[test]
    fn unknown_fields_are_ignored_and_optional_ones_default() {
        let a =
            announcement(r#"{"id":"box","kind":"host","protocol_version":81,"future":{"x":1}}"#)
                .unwrap();
        assert_eq!(a.format, 1);
        assert_eq!(a.name, "");
        assert!(a.capabilities.is_empty());
        assert_eq!(a.tenant, None);
    }

    #[test]
    fn an_invalid_id_is_refused_at_decode() {
        let long = "a".repeat(64);
        for id in ["", "Upper", "-lead", "has space", long.as_str()] {
            let json = format!(r#"{{"id":"{id}","kind":"host","protocol_version":81}}"#);
            assert!(
                matches!(
                    decode_first_frame(json.as_bytes()),
                    Err(DecodeError::Invalid(_))
                ),
                "{id:?}"
            );
        }
    }

    #[test]
    fn malformed_json_is_refused() {
        for body in [
            "",
            "not json",
            "{",
            r#"{"id":"box"}"#,
            r#"{"query":"drop"}"#,
        ] {
            assert!(
                matches!(
                    decode_first_frame(body.as_bytes()),
                    Err(DecodeError::Invalid(_))
                ),
                "{body:?}"
            );
        }
    }

    #[test]
    fn the_list_query_has_a_stable_encoding() {
        assert_eq!(
            serde_json::to_string(&LinkQuery::List).unwrap(),
            r#"{"query":"list"}"#
        );
        assert_eq!(
            decode_first_frame(br#"{"query":"list"}"#),
            Ok(FirstFrame::Query(LinkQuery::List))
        );
    }

    #[test]
    fn a_frame_above_the_cap_is_refused() {
        let body = vec![b' '; MAX_PREAMBLE_FRAME + 1];
        assert_eq!(
            decode_first_frame(&body),
            Err(DecodeError::TooLarge(MAX_PREAMBLE_FRAME + 1))
        );
    }

    #[test]
    fn the_verdicts_have_a_stable_encoding() {
        assert_eq!(
            serde_json::to_string(&LinkVerdict::Accepted {
                capabilities: BTreeSet::new()
            })
            .unwrap(),
            r#"{"verdict":"accepted","capabilities":[]}"#
        );
        let refused = LinkVerdict::Refused {
            reason: RefuseReason::VersionMismatch,
            orchestrator_version: 81,
            daemon_version: 70,
            message: "m".into(),
        };
        assert_eq!(
            serde_json::to_string(&refused).unwrap(),
            r#"{"verdict":"refused","reason":"version_mismatch","orchestrator_version":81,"daemon_version":70,"message":"m"}"#
        );
        assert_eq!(
            serde_json::from_str::<LinkVerdict>(&serde_json::to_string(&refused).unwrap()).unwrap(),
            refused
        );
    }

    #[test]
    fn an_old_accepted_frame_decodes_with_no_capabilities() {
        assert_eq!(
            serde_json::from_str::<LinkVerdict>(r#"{"verdict":"accepted"}"#).unwrap(),
            LinkVerdict::Accepted {
                capabilities: BTreeSet::new()
            }
        );
    }

    #[test]
    fn a_new_accepted_frame_decodes_on_an_old_reader() {
        // The verdict as a daemon of #2126 M1-M4 decodes it: a unit `Accepted`.
        #[derive(Debug, PartialEq, Deserialize)]
        #[serde(tag = "verdict", rename_all = "snake_case")]
        enum OldVerdict {
            Accepted,
        }
        let new = LinkVerdict::Accepted {
            capabilities: ["migration/1".to_owned()].into(),
        };
        let wire = serde_json::to_string(&new).unwrap();
        assert_eq!(
            serde_json::from_str::<OldVerdict>(&wire).unwrap(),
            OldVerdict::Accepted
        );
        assert_eq!(serde_json::from_str::<LinkVerdict>(&wire).unwrap(), new);
    }

    #[test]
    fn the_refusal_text_names_both_versions() {
        let id = WireDaemonId::new("a").unwrap();
        let text = refusal_message(RefuseReason::VersionMismatch, &id, 70, 81);
        assert!(text.contains("70") && text.contains("81"), "{text}");
        assert_ne!(
            text,
            refusal_message(RefuseReason::AlreadyLinked, &id, 70, 81)
        );
    }

    #[test]
    fn already_linked_and_version_mismatch_are_distinct() {
        assert_ne!(
            serde_json::to_string(&RefuseReason::AlreadyLinked).unwrap(),
            serde_json::to_string(&RefuseReason::VersionMismatch).unwrap()
        );
    }

    #[test]
    fn the_certificate_refusals_round_trip_with_distinct_words() {
        let all = [
            RefuseReason::VersionMismatch,
            RefuseReason::AlreadyLinked,
            RefuseReason::CertificateIdentity,
            RefuseReason::IdentityMismatch,
            RefuseReason::TenantMismatch,
            RefuseReason::Revoked,
            RefuseReason::KindMismatch,
            RefuseReason::CertificateNotEnrolled,
            RefuseReason::DuplicateName,
        ];
        for reason in all {
            let text = serde_json::to_string(&reason).unwrap();
            assert_eq!(serde_json::from_str::<RefuseReason>(&text).unwrap(), reason);
        }
        assert_eq!(
            serde_json::to_string(&RefuseReason::Revoked).unwrap(),
            "\"revoked\""
        );
        let words: std::collections::BTreeSet<_> = all.iter().map(|r| r.word()).collect();
        assert_eq!(words.len(), all.len());
    }

    #[test]
    fn the_edge_capability_is_the_documented_word() {
        assert_eq!(EDGE_MCP, "edge-mcp");
    }
}
