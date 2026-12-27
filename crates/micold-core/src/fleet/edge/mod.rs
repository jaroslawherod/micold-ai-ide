//! Names of the customer-edge feature (#2051, data-model.md Types): pure rules, no sockets.
//!
//! An [`EdgeName`] is the `metadata.name` of an `Edge` CR and the id its enrolled certificate
//! carries, so it is a DNS-1123 label that is also a valid daemon id. A [`ServerName`] is one of
//! the fixed MCP servers an edge runs. An [`ExposedName`] is the user-facing `edge/<name>/<server>`;
//! the relay upstream name is `edge-<name>-<server>` (research R4), unambiguous because neither
//! an edge name nor a server name contains `--`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

pub mod crd;
pub mod frame;

/// The longest edge name, in characters (research R4: leaves room in the relay name).
pub const MAX_EDGE_NAME_LEN: usize = 40;

/// Why a string is not an [`EdgeName`], [`ServerName`] or [`ExposedName`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameError(String);

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NameError {}

/// A validated edge name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EdgeName(String);

impl EdgeName {
    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for EdgeName {
    type Err = NameError;

    fn from_str(text: &str) -> Result<Self, NameError> {
        let label = !text.is_empty()
            && text.len() <= MAX_EDGE_NAME_LEN
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !text.starts_with('-')
            && !text.ends_with('-')
            && !text.contains("--");
        if label {
            Ok(Self(text.to_owned()))
        } else {
            Err(NameError(format!(
                "invalid edge name {text:?}: expected 1 to {MAX_EDGE_NAME_LEN} lower-case letters, \
                 digits or single hyphens, not starting or ending with a hyphen"
            )))
        }
    }
}

impl TryFrom<String> for EdgeName {
    type Error = NameError;

    fn try_from(text: String) -> Result<Self, NameError> {
        text.parse()
    }
}

impl From<EdgeName> for String {
    fn from(name: EdgeName) -> Self {
        name.0
    }
}

impl fmt::Display for EdgeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An MCP server an edge can run.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum ServerName {
    /// Grafana's MCP server.
    Grafana,
    /// The Kubernetes MCP server.
    Kubernetes,
}

impl ServerName {
    /// Every server, in the order the chart lists them.
    pub const ALL: [Self; 2] = [Self::Grafana, Self::Kubernetes];

    /// The name as text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grafana => "grafana",
            Self::Kubernetes => "kubernetes",
        }
    }
}

impl FromStr for ServerName {
    type Err = NameError;

    fn from_str(text: &str) -> Result<Self, NameError> {
        Self::ALL
            .into_iter()
            .find(|server| server.as_str() == text)
            .ok_or_else(|| {
                NameError(format!(
                    "unknown MCP server {text:?}: grafana or kubernetes"
                ))
            })
    }
}

impl fmt::Display for ServerName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The user-facing name of an edge's MCP server, `edge/<name>/<server>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExposedName {
    /// The edge.
    pub edge: EdgeName,
    /// The server on it.
    pub server: ServerName,
}

impl ExposedName {
    /// Parse `edge/<name>/<server>`.
    pub fn parse(text: &str) -> Result<Self, NameError> {
        let mut parts = text.split('/');
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some("edge"), Some(edge), Some(server), None) => Ok(Self {
                edge: edge.parse()?,
                server: server.parse()?,
            }),
            _ => Err(NameError(format!(
                "invalid MCP name {text:?}: expected edge/<name>/<server>"
            ))),
        }
    }

    /// The relay upstream name, `edge-<name>-<server>` (research R4).
    pub fn relay_name(&self) -> String {
        format!("edge-{}-{}", self.edge, self.server)
    }

    /// The exposed name of relay upstream `relay`, the inverse of [`Self::relay_name`].
    pub fn from_relay_name(relay: &str) -> Result<Self, NameError> {
        let bad = || NameError(format!("{relay:?} is not an edge relay name"));
        let rest = relay.strip_prefix("edge-").ok_or_else(bad)?;
        let (edge, server) = rest.rsplit_once('-').ok_or_else(bad)?;
        Ok(Self {
            edge: edge.parse()?,
            server: server.parse()?,
        })
    }
}

impl fmt::Display for ExposedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "edge/{}/{}", self.edge, self.server)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_name_is_a_short_dns_label_without_double_hyphen() {
        for good in ["acme", "a", "acme-prod-1", &"a".repeat(40)] {
            assert!(good.parse::<EdgeName>().is_ok(), "{good}");
        }
        for bad in [
            "",
            "Acme",
            "-a",
            "a-",
            "a--b",
            "a_b",
            "a.b",
            &"a".repeat(41),
        ] {
            assert!(bad.parse::<EdgeName>().is_err(), "{bad}");
        }
    }

    #[test]
    fn an_edge_name_is_a_valid_daemon_id() {
        let name: EdgeName = "acme-prod".parse().unwrap();
        assert!(name
            .as_str()
            .parse::<crate::platform::protocol::routing::WireDaemonId>()
            .is_ok());
    }

    #[test]
    fn a_server_is_grafana_or_kubernetes() {
        assert_eq!(
            "grafana".parse::<ServerName>().unwrap(),
            ServerName::Grafana
        );
        assert_eq!(ServerName::Kubernetes.to_string(), "kubernetes");
        assert!("postgres".parse::<ServerName>().is_err());
    }

    #[test]
    fn an_exposed_name_round_trips_and_names_its_relay_upstream() {
        let name = ExposedName::parse("edge/acme-prod/kubernetes").unwrap();
        assert_eq!(name.to_string(), "edge/acme-prod/kubernetes");
        assert_eq!(name.relay_name(), "edge-acme-prod-kubernetes");
        assert_eq!(
            ExposedName::from_relay_name(&name.relay_name()).unwrap(),
            name
        );
    }

    #[test]
    fn a_malformed_exposed_name_is_refused() {
        for bad in [
            "edge/acme",
            "edge/acme/grafana/x",
            "mcp/acme/grafana",
            "edge/Acme/grafana",
            "edge/acme/redis",
            "",
        ] {
            assert!(ExposedName::parse(bad).is_err(), "{bad}");
        }
        assert!(ExposedName::from_relay_name("srv-acme-grafana").is_err());
    }
}
