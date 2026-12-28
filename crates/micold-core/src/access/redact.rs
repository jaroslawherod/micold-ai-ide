//! `Secret<T>` (#1733, FR-020): a value that never reaches a log, an error text or a `Debug`
//! dump. It has no `Display` of the inner value, no `Serialize`, and no `Clone` of the inner
//! value: reading it takes the explicit [`Secret::expose`].

use std::fmt;

/// The text a secret prints as.
pub const REDACTED: &str = "[redacted]";

/// A secret value: `Debug` and `Display` print [`REDACTED`], whatever it holds.
pub struct Secret<T>(T);

impl<T> Secret<T> {
    /// Wrap `value`.
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// The inner value, for the one place that must use it (a hash, a header, a signature).
    pub fn expose(&self) -> &T {
        &self.0
    }

    /// The inner value, consumed.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(")?;
        f.write_str(REDACTED)?;
        f.write_str(")")
    }
}

impl<T> fmt::Display for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

/// `text` with every secret shape replaced by [`REDACTED`] (#1957, FR-023): PEM private-key
/// blocks, `Bearer` values, well-known token prefixes and the value of any `key=value` or
/// `key: value` whose key names a token, secret, password, credential or key. Applied to failure
/// texts, install output and request bodies before they are stored, logged or sent.
pub fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(BLOCK_BEGINS) {
        out.push_str(&scrub_words(&rest[..start]));
        out.push_str(REDACTED);
        rest = after_block(&rest[start..]).unwrap_or_default();
    }
    out.push_str(&scrub_words(rest));
    out
}

const BLOCK_BEGINS: &str = "-----BEGIN ";
const BLOCK_ENDS: &str = "-----END ";

/// What follows the first end of a PEM block in `text`, if it has one.
fn after_block(text: &str) -> Option<&str> {
    let (_, label) = text.split_once(BLOCK_ENDS)?;
    Some(label.split_once("-----").map_or("", |(_, after)| after))
}

/// [`scrub`] for a text that comes line by line: it knows a line that is inside of a PEM block, which
/// has no shape of its own.
#[derive(Debug, Default)]
pub struct LineScrub {
    in_block: bool,
}

/// What [`LineScrub::line`] makes of a line.
#[derive(Debug, PartialEq, Eq)]
pub enum ScrubbedLine {
    /// This is left of it.
    Kept(String),
    /// Nothing is.
    Gone,
    /// A block ends here whose begin did not come: the lines before it may be its body.
    EndsUnseen,
}

impl LineScrub {
    /// The next `line`, without its secrets.
    pub fn line(&mut self, line: &str) -> ScrubbedLine {
        let ends = line.find(BLOCK_ENDS);
        let begins = line.find(BLOCK_BEGINS);
        let mut rest = line;
        if self.in_block {
            let Some(after) = after_block(line) else {
                return ScrubbedLine::Gone;
            };
            self.in_block = false;
            rest = after;
        } else if ends.is_some_and(|end| begins.is_none_or(|begin| end < begin)) {
            return ScrubbedLine::EndsUnseen;
        }
        let last = rest.rfind(BLOCK_BEGINS);
        self.in_block = last.is_some_and(|at| after_block(&rest[at..]).is_none());
        if rest.trim().is_empty() && !line.trim().is_empty() {
            return ScrubbedLine::Gone;
        }
        ScrubbedLine::Kept(scrub(rest))
    }
}

/// Key names whose value is a secret.
const SECRET_KEYS: [&str; 8] = [
    "token",
    "secret",
    "password",
    "passwd",
    "credential",
    "api_key",
    "apikey",
    "authorization",
];

/// Value prefixes of well-known tokens.
const TOKEN_PREFIXES: [&str; 9] = [
    "mce_",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "sk-",
    "xoxb-",
    "glpat-",
];

fn names_secret(key: &str) -> bool {
    let key = key
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '_')
        .to_ascii_lowercase();
    key == "key" || key.ends_with("_key") || SECRET_KEYS.iter().any(|k| key.contains(k))
}

/// Line by line, word by word: a word after a secret-naming key, after `Bearer`, or with a known
/// token prefix becomes [`REDACTED`]; whitespace is kept.
fn scrub_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let mut hide_next = false;
        let mut previous = "";
        for (i, word) in line.split(' ').enumerate() {
            if i > 0 {
                out.push(' ');
            }
            let bare = word.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';'));
            let after_bearer = previous.eq_ignore_ascii_case("bearer");
            if let Some((key, value)) = word.split_once('=').filter(|(k, _)| names_secret(k)) {
                out.push_str(key);
                out.push('=');
                if !value.is_empty() {
                    out.push_str(REDACTED);
                }
                hide_next = value.is_empty();
            } else if hide_next || after_bearer || is_token(bare) {
                if bare.eq_ignore_ascii_case("bearer") {
                    out.push_str(word);
                } else {
                    out.push_str(REDACTED);
                    hide_next = false;
                }
            } else {
                out.push_str(word);
                hide_next = word.ends_with(':') && names_secret(word.trim_end_matches(':'));
                if hide_next && bare.is_empty() {
                    hide_next = false;
                }
            }
            previous = word;
        }
    }
    out
}

/// Whether `word` begins as a well-known token does.
pub(super) fn is_token(word: &str) -> bool {
    TOKEN_PREFIXES
        .iter()
        .any(|p| word.starts_with(p) && word.len() > p.len() + 6)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEM: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk=\nAAAA\n-----END OPENSSH PRIVATE KEY-----";

    #[test]
    fn scrub_removes_private_key_blocks() {
        let out = scrub(&format!("copy failed\n{PEM}\nafter"));
        assert!(!out.contains("b3BlbnNzaC1rZXk"), "{out}");
        assert!(
            out.contains("copy failed") && out.contains("after"),
            "{out}"
        );
        assert!(out.contains(REDACTED));
        let cut = scrub("x\n-----BEGIN PRIVATE KEY-----\nabcdef");
        assert!(!cut.contains("abcdef"), "{cut}");
    }

    #[test]
    fn scrub_removes_named_values_and_known_token_shapes() {
        for (input, secret) in [
            ("token=abc123XYZ rest", "abc123XYZ"),
            ("enrollment_token: s3cr3tvalue", "s3cr3tvalue"),
            ("Authorization: Bearer eyJhbGciOi.payload.sig", "eyJhbGciOi"),
            ("password=\"hunter2\"", "hunter2"),
            (
                "cloned with ghp_0123456789abcdefghijklmnop ok",
                "ghp_0123456789",
            ),
            ("key sk-ant-api03-AAAABBBBCCCC used", "sk-ant-api03"),
            ("API_KEY=zzz999", "zzz999"),
        ] {
            let out = scrub(input);
            assert!(!out.contains(secret), "{input:?} -> {out:?}");
            assert!(out.contains(REDACTED), "{input:?} -> {out:?}");
        }
    }

    #[test]
    fn scrub_keeps_text_without_secrets_unchanged() {
        let plain = "creating the pod failed: no space left on device (os error 28)\nstep 3 of 7";
        assert_eq!(scrub(plain), plain);
        assert_eq!(scrub("token count is 3"), "token count is 3");
    }

    #[test]
    fn a_provision_failure_reason_scrubbed_carries_no_credential() {
        use crate::fleet::provisioning::{FailureCause, ProvisionFailure, Step};
        let failure = ProvisionFailure::new(Step::CreatePod, FailureCause::CloneFailed)
            .with_output(format!("git: denied\n{PEM}\nsecret=topsecret1"));
        let reason = scrub(&failure.reason());
        assert!(
            !reason.contains("topsecret1") && !reason.contains("b3BlbnNz"),
            "{reason}"
        );
        assert!(reason.contains("creating the pod"), "{reason}");
    }

    #[test]
    fn debug_and_display_never_show_the_value() {
        let secret = Secret::new("hunter2".to_owned());
        assert_eq!(format!("{secret:?}"), "Secret([redacted])");
        assert_eq!(format!("{secret}"), "[redacted]");
        assert!(!format!("{:#?}", Some(&secret)).contains("hunter2"));
    }

    #[test]
    fn expose_and_into_inner_give_the_value_back() {
        let secret = Secret::new(vec![1u8, 2]);
        assert_eq!(secret.expose(), &[1, 2]);
        assert_eq!(secret.into_inner(), vec![1, 2]);
    }
}
