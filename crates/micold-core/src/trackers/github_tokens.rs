//! The GitHub token a daemon stores for its own git and `gh` (#2061 M5d2).
//!
//! A web client pastes the token; it lands in `<data_dir>/github/token` (mode 0600) and is never
//! sent back or logged. It is used only while the per-daemon "GitHub tokens" opt-in is on
//! (`<data_dir>/github/enabled`, a marker file): then [`active_entry`] is one more
//! `[[github.tokens]]` entry for `github.com`, so the git credential helper, the `gh` shim and the
//! daemon's own clone answer from it. A daemon in a cluster has no `gh` login; this is how it
//! clones a private repository and pushes.

use std::io;
use std::path::{Path, PathBuf};

use crate::platform::daemon_config::{GithubToken, SecretPath};

/// The token's name in the configuration's chooser; never shown.
pub const ENTRY_NAME: &str = "stored";
const TOKEN_FILE: &str = "token";
const ENABLED_FILE: &str = "enabled";

/// The directory the token and the opt-in live in: `<data_dir>/github`.
pub fn dir() -> Option<PathBuf> {
    crate::platform::paths::data_subdir("github")
}

/// `<dir>/github` for a `data_dir` named by the daemon's configuration.
pub fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("github")
}

/// The token file of `dir`.
pub fn token_path(dir: &Path) -> PathBuf {
    dir.join(TOKEN_FILE)
}

/// Whether the opt-in is on in `dir`.
pub fn is_enabled(dir: &Path) -> bool {
    dir.join(ENABLED_FILE).is_file()
}

/// Turn the opt-in on or off in `dir`.
pub fn set_enabled(dir: &Path, on: bool) -> io::Result<()> {
    if on {
        crate::platform::owner_only::write(dir, ENABLED_FILE, b"on\n").map(drop)
    } else {
        match std::fs::remove_file(dir.join(ENABLED_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Whether a non-blank token is stored in `dir`.
pub fn token_saved(dir: &Path) -> bool {
    std::fs::read_to_string(token_path(dir)).is_ok_and(|text| !text.trim().is_empty())
}

/// Why a pasted token is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenRefusal {
    /// Nothing but whitespace.
    Blank,
    /// Whitespace or control characters inside the token.
    Malformed,
}

/// The token to store for `pasted`: trimmed, not blank, one word.
pub fn parse_token(pasted: &str) -> Result<&str, TokenRefusal> {
    let token = pasted.trim();
    if token.is_empty() {
        Err(TokenRefusal::Blank)
    } else if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        Err(TokenRefusal::Malformed)
    } else {
        Ok(token)
    }
}

/// Store `token` in `dir`, or remove the file for `None`. Answers whether a token is stored now.
/// The caller has already checked `token` with [`parse_token`].
pub fn save_token(dir: &Path, token: Option<&str>) -> io::Result<bool> {
    match token {
        Some(token) => {
            crate::platform::owner_only::write(dir, TOKEN_FILE, token.as_bytes())?;
            Ok(true)
        }
        None => match std::fs::remove_file(token_path(dir)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(false),
        },
    }
}

/// The stored token as a `github.com` configuration entry, when the opt-in is on and a token is
/// stored in `dir`; `None` otherwise.
pub fn active_entry(dir: &Path) -> Option<GithubToken> {
    (is_enabled(dir) && token_saved(dir)).then(|| GithubToken {
        name: ENTRY_NAME.to_owned(),
        token_file: SecretPath::new(token_path(dir)),
        repos: None,
        host: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_trimmed_and_must_be_one_word() {
        assert_eq!(parse_token("  github_pat_x\n"), Ok("github_pat_x"));
        assert_eq!(parse_token(" \n"), Err(TokenRefusal::Blank));
        assert_eq!(parse_token("a b"), Err(TokenRefusal::Malformed));
        assert_eq!(parse_token("a\nb"), Err(TokenRefusal::Malformed));
    }

    #[test]
    fn the_entry_exists_only_while_the_opt_in_is_on_and_a_token_is_stored() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = dir_in(tmp.path());
        assert!(active_entry(&dir).is_none());
        assert!(save_token(&dir, Some("t")).unwrap());
        assert!(token_saved(&dir));
        assert!(active_entry(&dir).is_none(), "off by default");
        set_enabled(&dir, true).unwrap();
        let entry = active_entry(&dir).unwrap();
        assert_eq!(entry.token_file.path(), token_path(&dir));
        assert_eq!(entry.host, None);
        set_enabled(&dir, false).unwrap();
        assert!(active_entry(&dir).is_none());
        set_enabled(&dir, true).unwrap();
        assert!(!save_token(&dir, None).unwrap());
        assert!(active_entry(&dir).is_none());
        assert!(!save_token(&dir, None).unwrap(), "removing twice is fine");
    }

    #[cfg(unix)]
    #[test]
    fn the_token_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = dir_in(tmp.path());
        save_token(&dir, Some("t")).unwrap();
        let mode = std::fs::metadata(token_path(&dir))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }
}
