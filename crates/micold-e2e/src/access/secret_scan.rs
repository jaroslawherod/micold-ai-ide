//! The secret scan of #1733 M4 (T044, SC-007, FR-020): every secret value a run used is searched
//! for in everything the system recorded or displayed (pod logs, API error bodies, audit rows, a
//! database dump). A hit names the secret's label and the corpus, never the value, so a failing
//! scan does not leak into the test log either.
//!
//! The one deliberate exception is the generated bootstrap code, logged once on a line carrying
//! [`BOOTSTRAP_MARKER`] (FR-013): [`without_marker_lines`] drops those lines, and
//! [`marker_lines`] counts them, so a suite asserts "exactly one, and none after an owner exists".

/// The fixed marker of the one log line that shows a generated bootstrap code.
pub const BOOTSTRAP_MARKER: &str = "BOOTSTRAP-CODE-ONCE";

/// Secret values to look for, each under a label.
#[derive(Default)]
pub struct SecretScan {
    secrets: Vec<(String, String)>,
}

impl SecretScan {
    /// An empty scan.
    pub fn new() -> Self {
        Self::default()
    }

    /// Look for `value` as `label`. Values shorter than 8 bytes are refused: they would match
    /// by chance, and no real secret is that short.
    pub fn secret(mut self, label: &str, value: &str) -> Self {
        assert!(
            value.len() >= 8,
            "secret {label} is too short to scan for without false hits"
        );
        self.secrets.push((label.to_owned(), value.to_owned()));
        self
    }

    /// How many secrets are scanned for.
    pub fn len(&self) -> usize {
        self.secrets.len()
    }

    /// Whether no secret is scanned for.
    pub fn is_empty(&self) -> bool {
        self.secrets.is_empty()
    }

    /// The hits in `text`, named `corpus`: `"<label> in <corpus>"`, once per secret. The value is
    /// also looked for percent-encoded and base64-encoded, the two shapes a secret takes in a URL
    /// or a header.
    pub fn hits(&self, corpus: &str, text: &str) -> Vec<String> {
        use base64::Engine as _;
        self.secrets
            .iter()
            .filter(|(_, value)| {
                let encoded = base64::engine::general_purpose::STANDARD.encode(value);
                let url_encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value);
                text.contains(value.as_str())
                    || text.contains(&encoded)
                    || text.contains(&url_encoded)
                    || text.contains(&crate::access::fake_idp::percent_encode(value))
            })
            .map(|(label, _)| format!("{label} in {corpus}"))
            .collect()
    }

    /// Scan every `(corpus, text)` and panic with the hits, if any.
    pub fn assert_none(&self, corpora: &[(&str, &str)]) {
        let hits: Vec<String> = corpora
            .iter()
            .flat_map(|(name, text)| self.hits(name, text))
            .collect();
        assert!(hits.is_empty(), "secrets found where none may be: {hits:?}");
    }
}

/// `log` without the lines that carry [`BOOTSTRAP_MARKER`].
pub fn without_marker_lines(log: &str) -> String {
    log.lines()
        .filter(|line| !line.contains(BOOTSTRAP_MARKER))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The lines of `log` that carry [`BOOTSTRAP_MARKER`].
pub fn marker_lines(log: &str) -> Vec<&str> {
    log.lines()
        .filter(|line| line.contains(BOOTSTRAP_MARKER))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_in_any_common_shape_is_a_hit_that_names_no_value() {
        use base64::Engine as _;
        let scan = SecretScan::new().secret("client secret", "s3cr3t/value+1");
        assert!(scan.hits("log", "nothing here").is_empty());
        assert_eq!(
            scan.hits("log", "token=s3cr3t/value+1"),
            ["client secret in log"]
        );
        assert_eq!(scan.hits("url", "?s=s3cr3t%2Fvalue%2B1").len(), 1);
        let encoded = base64::engine::general_purpose::STANDARD.encode("s3cr3t/value+1");
        assert_eq!(scan.hits("header", &format!("Basic {encoded}")).len(), 1);
        let failure = std::panic::catch_unwind(|| {
            SecretScan::new()
                .secret("code", "ABCDEFGH12345678")
                .assert_none(&[("db dump", "x ABCDEFGH12345678 y")]);
        })
        .unwrap_err();
        let text = failure
            .downcast_ref::<String>()
            .cloned()
            .unwrap_or_default();
        assert!(text.contains("code in db dump") && !text.contains("ABCDEFGH12345678"));
    }

    #[test]
    fn the_bootstrap_marker_line_is_the_one_exception() {
        let log = "a\nWARN BOOTSTRAP-CODE-ONCE code=ABCDEFGH12345678\nb";
        assert_eq!(marker_lines(log).len(), 1);
        let scan = SecretScan::new().secret("bootstrap code", "ABCDEFGH12345678");
        assert_eq!(scan.hits("log", log).len(), 1);
        assert!(scan.hits("log", &without_marker_lines(log)).is_empty());
    }

    #[test]
    #[should_panic(expected = "too short")]
    fn a_short_secret_is_refused() {
        let _ = SecretScan::new().secret("x", "abc");
    }
}
