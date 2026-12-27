//! The orchestrator's named GitHub tokens (#2126, FR-001 to FR-003, research D1, D2).
//!
//! A token has a stable [`TokenId`] (mappings and hand-overs refer to it), a unique user-chosen
//! [`TokenName`] and an optional [`TokenOwner`] matched against a repository's owner (FR-006). The
//! value is a [`SecretToken`]: it lives only in an owner-only file `<data_dir>/github-tokens/<id>`
//! (directory 0700, file 0600, [`crate::platform::owner_only`]), never in the SQL store, a reply, a log or an
//! error text. [`ValueFiles`] is the only reader and writer of those files.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::access::scoped_credential::SecretToken;

/// The directory under the data directory that holds the value files.
pub const DIR: &str = "github-tokens";

/// The longest name, in characters.
pub const NAME_MAX: usize = 64;

/// The longest owner: GitHub's login limit.
pub const OWNER_MAX: usize = 39;

/// `<data_dir>/github-tokens`.
pub fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR)
}

/// Why a token request's input is refused; each maps to an error code the client translates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenRefusal {
    /// The name is blank, longer than [`NAME_MAX`] or has a control character.
    InvalidName,
    /// The owner is not a GitHub login (letters, digits and `-`, at most [`OWNER_MAX`]).
    InvalidOwner,
    /// The value is blank or has whitespace or a control character inside it (`invalid_token`).
    InvalidToken,
}

impl fmt::Display for TokenRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidName => "a token name is 1 to 64 characters with no control character",
            Self::InvalidOwner => "an owner is a GitHub login: letters, digits and '-'",
            Self::InvalidToken => "a token is one word: not blank, no whitespace inside",
        })
    }
}

/// A token's stable id: a UUID in text form.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenId(String);

impl TokenId {
    /// A fresh id.
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    /// `text` when it is a UUID, in its lower-case hyphenated form; `None` otherwise, so an id
    /// from a client can never name a path outside the value directory.
    pub fn parse(text: &str) -> Option<Self> {
        uuid::Uuid::parse_str(text.trim())
            .ok()
            .map(|id| Self(id.hyphenated().to_string()))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TokenId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A token's user-chosen name: trimmed, 1 to [`NAME_MAX`] characters, no control character.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenName(String);

impl TokenName {
    /// `text`, trimmed, when it is a valid name.
    pub fn parse(text: &str) -> Result<Self, TokenRefusal> {
        let name = text.trim();
        let length = name.chars().count();
        if length == 0 || length > NAME_MAX || name.chars().any(char::is_control) {
            return Err(TokenRefusal::InvalidName);
        }
        Ok(Self(name.to_owned()))
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The repository owner a token is declared for: a GitHub login, compared ASCII
/// case-insensitively (FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TokenOwner(String);

impl TokenOwner {
    /// The owner `text` names: `None` for absent or blank text (a token with no owner never
    /// matches by owner); refused when it is not a GitHub login.
    pub fn parse(text: Option<&str>) -> Result<Option<Self>, TokenRefusal> {
        let Some(owner) = text.map(str::trim).filter(|t| !t.is_empty()) else {
            return Ok(None);
        };
        let login = owner.len() <= OWNER_MAX
            && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if login {
            Ok(Some(Self(owner.to_owned())))
        } else {
            Err(TokenRefusal::InvalidOwner)
        }
    }

    /// The owner as text, as the user typed it.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is `repo_owner`, ignoring ASCII case.
    pub fn matches(&self, repo_owner: &str) -> bool {
        self.0.eq_ignore_ascii_case(repo_owner)
    }
}

/// The value to store for `pasted`: trimmed, one word ([`crate::trackers::github_tokens::parse_token`]'s
/// rule); anything else is [`TokenRefusal::InvalidToken`]. The refusal never carries the value.
pub fn parse_value(pasted: &str) -> Result<SecretToken, TokenRefusal> {
    crate::trackers::github_tokens::parse_token(pasted)
        .map(SecretToken::new)
        .map_err(|_| TokenRefusal::InvalidToken)
}

/// The owner-only value files, one per token id.
#[derive(Debug, Clone)]
pub struct ValueFiles {
    dir: PathBuf,
}

impl ValueFiles {
    /// The files in `dir` (normally [`dir_in`] of the data directory).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Store `value` for `id`, replacing any earlier one; the file is owner-only before any byte
    /// of the value reaches it.
    pub fn save(&self, id: &TokenId, value: &SecretToken) -> io::Result<()> {
        crate::platform::owner_only::write(&self.dir, id.as_str(), value.expose().as_bytes())
            .map(drop)
    }

    /// The value stored for `id`, `None` when there is none.
    pub fn read(&self, id: &TokenId) -> io::Result<Option<SecretToken>> {
        match std::fs::read_to_string(self.dir.join(id.as_str())) {
            Ok(text) => Ok(parse_value(&text).ok()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// A mask of every stored value (#2816, FR-017). A value that cannot be read is left out: what
    /// it hides is not worth refusing the text for.
    pub fn mask(&self) -> crate::sessions::secret_mask::SecretMask {
        let mut mask = crate::sessions::secret_mask::SecretMask::default();
        let ids = self.ids().unwrap_or_default();
        for value in ids.iter().filter_map(|id| self.read(id).ok().flatten()) {
            mask.add(&value);
        }
        mask
    }

    /// Whether a value is stored for `id`.
    pub fn is_saved(&self, id: &TokenId) -> bool {
        matches!(self.read(id), Ok(Some(_)))
    }

    /// Remove `id`'s value; removing a missing one is fine.
    pub fn remove(&self, id: &TokenId) -> io::Result<()> {
        match std::fs::remove_file(self.dir.join(id.as_str())) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Delete the `.<id>.tmp` files a save interrupted between create and rename left behind:
    /// each may hold a value no row lists (start-up repair, data-model.md).
    pub fn remove_temporaries(&self) -> io::Result<()> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let temporary = name
                .to_str()
                .is_some_and(|n| n.starts_with('.') && n.ends_with(".tmp"));
            if temporary {
                match std::fs::remove_file(entry.path()) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// The ids that have a value file, for the start-up repair (data-model.md): a file without its
    /// row is deleted.
    pub fn ids(&self) -> io::Result<Vec<TokenId>> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            if let Some(id) = name.to_str().and_then(TokenId::parse) {
                if id.as_str() == name.to_str().unwrap_or_default() {
                    ids.push(id);
                }
            }
        }
        ids.sort();
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_trimmed_not_blank_short_and_has_no_control_character() {
        assert_eq!(TokenName::parse("  acme ").unwrap().as_str(), "acme");
        assert_eq!(TokenName::parse(" \t"), Err(TokenRefusal::InvalidName));
        assert_eq!(TokenName::parse("a\u{7}b"), Err(TokenRefusal::InvalidName));
        assert!(TokenName::parse(&"x".repeat(NAME_MAX)).is_ok());
        assert_eq!(
            TokenName::parse(&"x".repeat(NAME_MAX + 1)),
            Err(TokenRefusal::InvalidName)
        );
    }

    #[test]
    fn a_blank_or_spaced_value_is_an_invalid_token() {
        assert_eq!(parse_value("  ").unwrap_err(), TokenRefusal::InvalidToken);
        assert_eq!(parse_value("").unwrap_err(), TokenRefusal::InvalidToken);
        assert_eq!(
            parse_value("ab cd").unwrap_err(),
            TokenRefusal::InvalidToken
        );
        assert_eq!(
            parse_value("github_pat_1\n").unwrap().expose(),
            "github_pat_1"
        );
    }

    #[test]
    fn an_owner_is_optional_a_login_and_matched_ignoring_case() {
        assert_eq!(TokenOwner::parse(None), Ok(None));
        assert_eq!(TokenOwner::parse(Some("  ")), Ok(None));
        let owner = TokenOwner::parse(Some(" Acme-Org ")).unwrap().unwrap();
        assert_eq!(owner.as_str(), "Acme-Org");
        assert!(owner.matches("acme-org"));
        assert!(!owner.matches("acme"));
        assert_eq!(
            TokenOwner::parse(Some("acme/repo")),
            Err(TokenRefusal::InvalidOwner)
        );
    }

    #[test]
    fn an_id_is_a_uuid_and_never_a_path() {
        let id = TokenId::generate();
        assert_eq!(TokenId::parse(id.as_str()), Some(id));
        assert_eq!(TokenId::parse("../etc/passwd"), None);
        assert_eq!(TokenId::parse(""), None);
    }

    #[test]
    fn values_are_saved_read_listed_and_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let files = ValueFiles::new(dir_in(tmp.path()));
        let (a, b) = (TokenId::generate(), TokenId::generate());
        assert_eq!(files.ids().unwrap(), Vec::new());
        files.save(&a, &SecretToken::new("va")).unwrap();
        files.save(&b, &SecretToken::new("vb")).unwrap();
        files.save(&a, &SecretToken::new("va2")).unwrap();
        assert_eq!(files.read(&a).unwrap().unwrap().expose(), "va2");
        let mut both = vec![a.clone(), b.clone()];
        both.sort();
        assert_eq!(files.ids().unwrap(), both);
        files.remove(&a).unwrap();
        files.remove(&a).unwrap();
        assert!(!files.is_saved(&a));
        assert!(files.is_saved(&b));
    }

    #[cfg(unix)]
    #[test]
    fn the_value_file_and_its_directory_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = dir_in(tmp.path());
        let id = TokenId::generate();
        ValueFiles::new(dir.clone())
            .save(&id, &SecretToken::new("v"))
            .unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode();
        assert_eq!(mode(&dir.join(id.as_str())) & 0o077, 0);
        assert_eq!(mode(&dir) & 0o077, 0);
    }
}
