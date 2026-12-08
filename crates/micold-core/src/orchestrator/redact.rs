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
}
