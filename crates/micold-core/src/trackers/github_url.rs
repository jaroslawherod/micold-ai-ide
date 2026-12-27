//! A GitHub repository named by URL (#2081, FR-002, FR-009): one canonical `owner/repo` identity
//! for every accepted form, so `https://github.com/O/R` and `git@github.com:o/r.git` are one project.

use std::fmt;

use crate::workspaces::project_identity::ProjectIdentity;

/// A GitHub repository: owner and name, lower-cased, without `.git`. Built only by
/// [`parse_github_url`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RepoIdentity {
    owner: String,
    repo: String,
}

/// Why a URL is not a GitHub repository URL. Carries no text: the client words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidUrl;

impl RepoIdentity {
    /// The owner.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// The repository's name.
    pub fn repo(&self) -> &str {
        &self.repo
    }

    /// The canonical URL every accepted form is cloned from (FR-004).
    pub fn clone_url(&self) -> String {
        format!("https://github.com/{}/{}.git", self.owner, self.repo)
    }

    /// The repository a project identity names: `Some` only for `remote:github.com/<owner>/<repo>`.
    pub fn from_project_identity(identity: &ProjectIdentity) -> Option<Self> {
        let rest = identity.as_str().strip_prefix("remote:")?;
        parse_github_url(&format!("https://{rest}")).ok()
    }
}

impl fmt::Display for RepoIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.repo)
    }
}

fn segment(text: &str) -> Option<String> {
    let ok = !text.is_empty()
        && !text.starts_with('.')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then(|| text.to_ascii_lowercase())
}

/// Parse `https://github.com/owner/repo[.git][/]` or `git@github.com:owner/repo[.git]` in any case,
/// surrounding whitespace trimmed. Another host, an extra path, credentials, a port or a query is
/// refused.
pub fn parse_github_url(url: &str) -> Result<RepoIdentity, InvalidUrl> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let path = if lower.starts_with("https://github.com/") {
        &url["https://github.com/".len()..]
    } else if lower.starts_with("git@github.com:") {
        &url["git@github.com:".len()..]
    } else {
        return Err(InvalidUrl);
    };
    let path = path.strip_suffix('/').unwrap_or(path);
    let mut parts = path.split('/');
    let (Some(owner), Some(repo), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(InvalidUrl);
    };
    let repo = match repo.len().checked_sub(4) {
        Some(cut)
            if repo
                .get(cut..)
                .is_some_and(|t| t.eq_ignore_ascii_case(".git")) =>
        {
            &repo[..cut]
        }
        _ => repo,
    };
    match (segment(owner), segment(repo)) {
        (Some(owner), Some(repo)) => Ok(RepoIdentity { owner, repo }),
        _ => Err(InvalidUrl),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(url: &str) -> String {
        parse_github_url(url).map(|r| r.to_string()).unwrap()
    }

    #[test]
    fn every_accepted_form_gives_one_identity() {
        for url in [
            "https://github.com/o/r",
            "https://github.com/o/r.git",
            "https://github.com/o/r/",
            "HTTPS://GitHub.com/O/R.GIT",
            "  https://github.com/o/r\n",
            "git@github.com:o/r.git",
            "git@github.com:O/r",
        ] {
            assert_eq!(id(url), "o/r", "{url}");
        }
    }

    #[test]
    fn the_clone_url_is_canonical_https() {
        let r = parse_github_url("git@github.com:Me/App.git").unwrap();
        assert_eq!(r.clone_url(), "https://github.com/me/app.git");
        assert_eq!((r.owner(), r.repo()), ("me", "app"));
    }

    #[test]
    fn other_urls_are_refused() {
        for url in [
            "",
            "   ",
            "https://gitlab.com/o/r",
            "https://github.com/o",
            "https://github.com/o/r/tree/main",
            "https://user:tok@github.com/o/r",
            "https://tok@github.com/o/r",
            "https://github.com:443/o/r",
            "https://github.com/o/r?x=1",
            "https://github.com/o/r#x",
            "http://github.com/o/r",
            "ssh://git@github.com/o/r",
            "git@github.com:o/r/x",
            "https://github.com/../r",
            "https://github.com/o/.git",
            "github.com/o/r",
        ] {
            assert_eq!(parse_github_url(url), Err(InvalidUrl), "{url:?}");
        }
    }

    #[test]
    fn only_a_github_remote_identity_names_a_repository() {
        let named = |text: &str| {
            RepoIdentity::from_project_identity(&ProjectIdentity::new(text).unwrap())
                .map(|r| r.to_string())
        };
        assert_eq!(named("remote:github.com/O/R").as_deref(), Some("o/r"));
        assert_eq!(named("remote:gitlab.com/o/r"), None);
        assert_eq!(named("override:github.com/o/r"), None);
        assert_eq!(named("local:d1:/src/r"), None);
    }

    #[test]
    fn non_ascii_and_dot_led_names_are_refused_without_panicking() {
        for url in [
            "https://github.com/o/éabc",
            "https://github.com/o/ébc",
            "https://github.com/o/.partial-foo",
            "https://github.com/.o/r",
        ] {
            assert_eq!(parse_github_url(url), Err(InvalidUrl), "{url}");
        }
    }
}
