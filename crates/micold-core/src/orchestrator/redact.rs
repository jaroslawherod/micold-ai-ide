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

/// `text` with every enrollment token (`mce_...`) and PEM private-key block replaced by
/// [`REDACTED`]: what a delivery failure's reason passes through before it is logged, audited or
/// sent to a client (#1731, FR-003).
pub fn scrub_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("-----BEGIN ") {
            let end = after.find("-----END ").and_then(|at| {
                let from = at + "-----END ".len();
                after[from..]
                    .find("-----")
                    .map(|close| from + close + "-----".len())
            });
            out.push_str(REDACTED);
            rest = end.map_or("", |end| &after[end..]);
        } else if rest.starts_with(super::enroll::TOKEN_PREFIX) {
            let len = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(rest.len());
            out.push_str(REDACTED);
            rest = &rest[len..];
        } else {
            let c = rest.chars().next().unwrap_or_default();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
    #[test]
    fn scrub_secrets_removes_tokens_and_key_blocks_and_keeps_the_rest() {
        let text = "write failed: token mce_AbC-12_x rejected, key -----BEGIN PRIVATE KEY-----\nMIIB\n-----END PRIVATE KEY-----\n done é";
        let scrubbed = scrub_secrets(text);
        assert!(
            !scrubbed.contains("AbC") && !scrubbed.contains("MIIB"),
            "{scrubbed}"
        );
        assert!(
            scrubbed.starts_with("write failed: token [redacted] rejected"),
            "{scrubbed}"
        );
        assert!(scrubbed.ends_with("done é"), "{scrubbed}");
        assert_eq!(scrub_secrets("nothing here"), "nothing here");
        assert_eq!(
            scrub_secrets("-----BEGIN KEY-----\nunterminated"),
            "[redacted]"
        );
    }
}
