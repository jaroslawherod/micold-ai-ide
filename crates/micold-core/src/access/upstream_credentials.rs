//! The orchestrator's upstream credentials for the MCP credential relay (#2175, FR-037, FR-038,
//! FR-043; plan D20).
//!
//! An upstream credential is a unique [`UpstreamName`], the [`UpstreamUrl`] of an MCP or HTTP
//! server, an [`UpstreamAuth`] saying which header carries the value, and the value, a
//! [`SecretToken`] that lives only in an owner-only file under `<data_dir>/upstream-credentials/`
//! ([`value_files`], the GitHub token store's [`ValueFiles`] on another directory). A session never
//! holds the value: the daemon's relay adds the header on the way out. Nothing here prints a value:
//! [`UpstreamGrant`]'s `Debug` redacts it like [`SecretToken`]'s.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::access::scoped_credential::SecretToken;
use crate::trackers::github_token_store::ValueFiles;

/// The directory under the data directory that holds the value files.
pub const DIR: &str = "upstream-credentials";

/// The longest name, in characters.
pub const NAME_MAX: usize = 64;

/// `<data_dir>/upstream-credentials`.
pub fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR)
}

/// The owner-only value files of `data_dir`.
pub fn value_files(data_dir: &Path) -> ValueFiles {
    ValueFiles::new(dir_in(data_dir))
}

/// Why an upstream credential's input is refused; each maps to an error code the client translates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamRefusal {
    /// The name is not 1 to [`NAME_MAX`] of letters, digits, `.`, `_` and `-` (it is a URL segment).
    InvalidName,
    /// The URL is not `https` (or `http` for loopback and cluster-local hosts), has userinfo, a
    /// query or a fragment, or no host.
    InvalidUrl,
    /// The header name is not an HTTP token, or the scheme has a space or control character.
    InvalidAuth,
    /// The value is blank or has whitespace or a control character inside it.
    InvalidValue,
}

impl UpstreamRefusal {
    /// The client's error code.
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidName => "invalid_upstream_name",
            Self::InvalidUrl => "invalid_upstream_url",
            Self::InvalidAuth => "invalid_upstream_auth",
            Self::InvalidValue => "invalid_upstream_value",
        }
    }
}

impl fmt::Display for UpstreamRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidName => "a name is 1 to 64 letters, digits, '.', '_' or '-'",
            Self::InvalidUrl => "an upstream URL is https (http only for localhost), with a host and no user, query or fragment",
            Self::InvalidAuth => "an auth header is an HTTP header name, with an optional scheme such as Bearer",
            Self::InvalidValue => "a value is one word: not blank, no whitespace inside",
        })
    }
}

/// An upstream credential's unique name: also the path segment of its relay URL.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UpstreamName(String);

impl UpstreamName {
    /// `text`, trimmed, when it is a valid name.
    pub fn parse(text: &str) -> Result<Self, UpstreamRefusal> {
        let name = text.trim();
        let valid = !name.is_empty()
            && name.chars().count() <= NAME_MAX
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            && name != "."
            && name != "..";
        if valid {
            Ok(Self(name.to_owned()))
        } else {
            Err(UpstreamRefusal::InvalidName)
        }
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for UpstreamName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An upstream's base URL: `https`, or `http` for a loopback or cluster-local host, with a host
/// and no userinfo, query or fragment. Trailing `/` is dropped.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UpstreamUrl(String);

impl UpstreamUrl {
    /// `text`, trimmed, when it is a valid upstream URL.
    pub fn parse(text: &str) -> Result<Self, UpstreamRefusal> {
        let text = text.trim();
        let (scheme, rest) = text.split_once("://").ok_or(UpstreamRefusal::InvalidUrl)?;
        let authority_end = rest.find('/').unwrap_or(rest.len());
        let (authority, path) = rest.split_at(authority_end);
        let bad_char =
            |c: char| c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '\\');
        if authority.is_empty()
            || authority.contains('@')
            || text.chars().any(bad_char)
            || path.split('/').any(|s| s == "..")
        {
            return Err(UpstreamRefusal::InvalidUrl);
        }
        let host = host_of(authority);
        let local = host == "localhost"
            || host == "127.0.0.1"
            || host == "[::1]"
            || host.ends_with(".svc")
            || host.ends_with(".svc.cluster.local");
        let allowed = match scheme {
            "https" => true,
            "http" => local,
            _ => false,
        };
        if !allowed || host.is_empty() {
            return Err(UpstreamRefusal::InvalidUrl);
        }
        Ok(Self(text.trim_end_matches('/').to_owned()))
    }

    /// The URL as text, with no trailing `/`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The URL the relay calls for `suffix` (the part of the agent's path after `/u/<name>`):
    /// the base, then the suffix. The host never changes (FR-041).
    pub fn join(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.0)
    }
}

/// The host of an authority, without its port.
fn host_of(authority: &str) -> &str {
    if authority.starts_with('[') {
        authority.find(']').map_or(authority, |i| &authority[..=i])
    } else {
        authority.split(':').next().unwrap_or_default()
    }
}

/// How an upstream takes its credential. Static header or API key first (FR-038); the enum is
/// `non_exhaustive` so an OAuth kind with a refresh by the orchestrator is a later addition.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum UpstreamAuth {
    /// The value goes in header `name`, after `scheme` and a space when there is one
    /// (`Authorization` with `Bearer` is the usual bearer token).
    Header {
        /// The header's name.
        name: String,
        /// The scheme before the value, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scheme: Option<String>,
    },
}

impl UpstreamAuth {
    /// A header auth, checked: `name` is an HTTP token, `scheme` has no whitespace or control.
    pub fn header(name: &str, scheme: Option<&str>) -> Result<Self, UpstreamRefusal> {
        let name = name.trim();
        let scheme = scheme.map(str::trim).filter(|s| !s.is_empty());
        let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
        let name_ok = !name.is_empty() && name.chars().all(token);
        let scheme_ok = scheme.is_none_or(|s| s.chars().all(|c| c.is_ascii_graphic()));
        if name_ok && scheme_ok {
            Ok(Self::Header {
                name: name.to_owned(),
                scheme: scheme.map(str::to_owned),
            })
        } else {
            Err(UpstreamRefusal::InvalidAuth)
        }
    }

    /// Re-check a decoded value (an order from another orchestrator is not trusted).
    pub fn validated(&self) -> Result<(), UpstreamRefusal> {
        match self {
            Self::Header { name, scheme } => Self::header(name, scheme.as_deref()).map(drop),
        }
    }

    /// The header the relay adds for `value`: its name and its text.
    pub fn header_for(&self, value: &SecretToken) -> (String, String) {
        match self {
            Self::Header { name, scheme } => (
                name.clone(),
                match scheme {
                    Some(scheme) => format!("{scheme} {}", value.expose()),
                    None => value.expose().to_owned(),
                },
            ),
        }
    }
}

/// The value to store for `pasted`: trimmed, one word. The refusal never carries the value.
pub fn parse_value(pasted: &str) -> Result<SecretToken, UpstreamRefusal> {
    crate::trackers::github_token_store::parse_value(pasted)
        .map_err(|_| UpstreamRefusal::InvalidValue)
}

/// What the orchestrator lists for a credential: everything but the value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamCredential {
    /// The unique name.
    pub name: UpstreamName,
    /// The upstream's base URL.
    pub url: UpstreamUrl,
    /// How the value is sent.
    pub auth: UpstreamAuth,
}

/// One credential handed to a daemon with a work order (FR-039): the metadata and the value. Its
/// `Debug` prints the value as `<redacted>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamGrant {
    /// The credential, for audit rows and error messages.
    pub credential: UpstreamCredential,
    /// The value.
    pub value: SecretToken,
}

/// The `Authorization` scheme of the per-session relay token the agent presents.
pub const RELAY_SCHEME: &str = "Bearer";

/// The path prefix of an upstream on the relay: `/u/<name>`.
pub fn relay_path(name: &UpstreamName) -> String {
    format!("/u/{name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROBE: &str = "UPSTREAM-SECRET-PROBE-42";

    #[test]
    fn a_name_is_a_url_segment() {
        assert_eq!(
            UpstreamName::parse(" metrics.v2 ").unwrap().as_str(),
            "metrics.v2"
        );
        for bad in ["", "a b", "a/b", "..", ".", "é", &"x".repeat(NAME_MAX + 1)] {
            assert_eq!(
                UpstreamName::parse(bad),
                Err(UpstreamRefusal::InvalidName),
                "{bad}"
            );
        }
        assert!(UpstreamName::parse(&"x".repeat(NAME_MAX)).is_ok());
    }

    #[test]
    fn a_url_is_https_or_local_http_without_userinfo_query_or_fragment() {
        assert_eq!(
            UpstreamUrl::parse("https://mcp.example.com/api/")
                .unwrap()
                .as_str(),
            "https://mcp.example.com/api"
        );
        for ok in [
            "http://127.0.0.1:8080/mcp",
            "http://localhost/mcp",
            "http://[::1]:9/x",
            "http://fake.default.svc/mcp",
            "http://fake.default.svc.cluster.local:8080",
        ] {
            assert!(UpstreamUrl::parse(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://mcp.example.com/",
            "ftp://x/",
            "https://u:p@x/",
            "https://x/?k=v",
            "https://x/#f",
            "https:///path",
            "https://x/a b",
            "https://x/../etc",
            "mcp.example.com",
            "",
        ] {
            assert_eq!(
                UpstreamUrl::parse(bad),
                Err(UpstreamRefusal::InvalidUrl),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_url_joins_a_suffix_without_changing_its_host() {
        let url = UpstreamUrl::parse("https://mcp.example.com/api").unwrap();
        assert_eq!(
            url.join("/tools/list"),
            "https://mcp.example.com/api/tools/list"
        );
        assert_eq!(url.join(""), "https://mcp.example.com/api");
    }

    #[test]
    fn an_auth_header_names_a_header_and_an_optional_scheme() {
        let bearer = UpstreamAuth::header("Authorization", Some("Bearer")).unwrap();
        assert_eq!(
            bearer.header_for(&SecretToken::new("v")),
            ("Authorization".to_owned(), "Bearer v".to_owned())
        );
        let key = UpstreamAuth::header("X-Api-Key", None).unwrap();
        assert_eq!(
            key.header_for(&SecretToken::new("v")),
            ("X-Api-Key".to_owned(), "v".to_owned())
        );
        for (name, scheme) in [("", None), ("A B", None), ("A:B", None), ("A", Some("a b"))] {
            assert_eq!(
                UpstreamAuth::header(name, scheme),
                Err(UpstreamRefusal::InvalidAuth)
            );
        }
    }

    #[test]
    fn a_value_is_one_word_and_refusals_never_carry_it() {
        assert_eq!(parse_value(&format!(" {PROBE}\n")).unwrap().expose(), PROBE);
        for bad in ["", "  ", "a b", "a\nb"] {
            let refusal = parse_value(bad).unwrap_err();
            assert_eq!(refusal, UpstreamRefusal::InvalidValue);
            assert!(!format!("{refusal:?}{refusal}").contains("a b"));
        }
    }

    #[test]
    fn a_value_is_in_no_debug_serialisation_or_error_text() {
        let grant = UpstreamGrant {
            credential: UpstreamCredential {
                name: UpstreamName::parse("metrics").unwrap(),
                url: UpstreamUrl::parse("https://m.example.com").unwrap(),
                auth: UpstreamAuth::header("Authorization", Some("Bearer")).unwrap(),
            },
            value: SecretToken::new(PROBE),
        };
        assert!(!format!("{grant:?}").contains(PROBE));
        assert!(format!("{grant:?}").contains("<redacted>"));
        // The listing type has no value field at all.
        let listed = serde_json::to_string(&grant.credential).unwrap();
        assert!(!listed.contains(PROBE));
        let back: UpstreamGrant =
            serde_json::from_str(&serde_json::to_string(&grant).unwrap()).unwrap();
        assert_eq!(back, grant);
        for refusal in [
            UpstreamRefusal::InvalidName,
            UpstreamRefusal::InvalidUrl,
            UpstreamRefusal::InvalidAuth,
            UpstreamRefusal::InvalidValue,
        ] {
            assert!(!format!("{refusal} {refusal:?} {}", refusal.code()).contains(PROBE));
        }
    }

    #[cfg(unix)]
    #[test]
    fn value_files_are_owner_only_and_removed_with_the_credential() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let files = value_files(tmp.path());
        let id = crate::trackers::github_token_store::TokenId::generate();
        files.save(&id, &SecretToken::new(PROBE)).unwrap();
        let mode = std::fs::metadata(dir_in(tmp.path()).join(id.as_str()))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
        assert_eq!(files.read(&id).unwrap().unwrap().expose(), PROBE);
        files.remove(&id).unwrap();
        assert!(files.read(&id).unwrap().is_none());
    }

    #[test]
    fn a_relay_path_is_the_names_segment() {
        assert_eq!(relay_path(&UpstreamName::parse("m").unwrap()), "/u/m");
    }
}
