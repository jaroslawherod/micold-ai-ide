//! A project's repositories (#2778, FR-080..087): the label a repository is shown under and the
//! check a new repository's URL must pass. Pure; the daemon stores the rows.

/// One repository of a project, as stored (`project_repositories`, migration 0021).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// Runtime-set id, unique within the project.
    pub id: String,
    /// [`repository_label`] at the time it was added; never renumbered.
    pub label: String,
    /// `None` only for a migrated project that had no URL (R16 deviation).
    pub url: Option<String>,
    pub default_branch: Option<String>,
    /// Exactly one repository of a project is the harness.
    pub harness: bool,
}

/// Why a repository URL is refused (`invalid_repository_url`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidRepositoryUrl;

/// The label of a repository: the URL's last path segment without `.git`, lower-cased; on a
/// clash with a label in `taken`, `-2`, `-3`, ... A stored label is never recomputed.
pub fn repository_label(url: &str, taken: &[&str]) -> String {
    let base = last_segment(url)
        .unwrap_or("repository")
        .to_ascii_lowercase();
    if !taken.contains(&base.as_str()) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken.contains(&candidate.as_str()))
        .expect("an unbounded range always finds a free label")
}

/// The label of a migrated repository that has no URL: the project identity, lower-cased.
pub fn identity_label(identity: &str) -> String {
    let segment = identity
        .rsplit(['/', ':'])
        .find(|s| !s.is_empty())
        .unwrap_or(identity);
    segment.to_ascii_lowercase()
}

fn last_segment(url: &str) -> Option<&str> {
    let trimmed = url.trim_end_matches('/');
    let segment = trimmed.rsplit(['/', ':']).next()?;
    let segment = segment.strip_suffix(".git").unwrap_or(segment);
    (!segment.is_empty()).then_some(segment)
}

/// Accept `https://host/path`, `ssh://host/path` and `git@host:path` with a non-empty path and no
/// whitespace; refuse everything else.
pub fn check_repository_url(url: &str) -> Result<(), InvalidRepositoryUrl> {
    if url.is_empty() || url.len() > 2048 || url.chars().any(char::is_whitespace) {
        return Err(InvalidRepositoryUrl);
    }
    let (host, path) = if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("ssh://"))
    {
        rest.split_once('/').ok_or(InvalidRepositoryUrl)?
    } else if let Some(rest) = url.strip_prefix("git@") {
        rest.split_once(':').ok_or(InvalidRepositoryUrl)?
    } else {
        return Err(InvalidRepositoryUrl);
    };
    // Only the transport's user name may precede the host (`git@`, `ssh://git@`): an https URL
    // with userinfo would carry a credential into the audit log and every client's feed.
    let host = match host.rsplit_once('@') {
        Some(_) if url.starts_with("https://") => return Err(InvalidRepositoryUrl),
        Some((user, _)) if user.contains(':') => return Err(InvalidRepositoryUrl),
        Some((_, host)) => host,
        None => host,
    };
    if host.is_empty() || last_segment(path).is_none() {
        return Err(InvalidRepositoryUrl);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_is_last_segment_without_git_lower_cased() {
        let cases = [
            ("https://example.invalid/acme/Web.git", "web"),
            ("https://example.invalid/acme/api/", "api"),
            ("git@example.invalid:acme/CLI.git", "cli"),
            ("ssh://git@example.invalid/acme/core", "core"),
        ];
        for (url, want) in cases {
            assert_eq!(repository_label(url, &[]), want, "{url}");
        }
    }

    #[test]
    fn label_clash_gets_the_next_free_suffix() {
        let url = "https://example.invalid/other/web.git";
        assert_eq!(repository_label(url, &["web"]), "web-2");
        assert_eq!(repository_label(url, &["web", "web-2"]), "web-3");
        // A removed `web-2` is reused only as a fresh label; stored ones are never renumbered.
        assert_eq!(repository_label(url, &["web", "web-3"]), "web-2");
    }

    #[test]
    fn identity_label_takes_the_last_segment() {
        assert_eq!(identity_label("override:Payments"), "payments");
        assert_eq!(identity_label("example.invalid/acme/Api"), "api");
    }

    #[test]
    fn url_check_accepts_the_three_forms() {
        for url in [
            "https://example.invalid/a-web",
            "https://example.invalid/acme/a.git",
            "ssh://git@example.invalid/acme/a",
            "git@example.invalid:acme/a.git",
        ] {
            assert_eq!(check_repository_url(url), Ok(()), "{url}");
        }
    }

    #[test]
    fn url_check_refuses_malformed() {
        for url in [
            "",
            "example.invalid/a",
            "http://example.invalid/a",
            "https://example.invalid",
            "https://example.invalid/",
            "https:///a",
            "https://example.invalid/a b",
            "git@example.invalid",
            "file:///tmp/a",
            // A credential before the host never passes (it would reach the audit log and the feed).
            "https://x-access-token:ghp_secret@github.com/acme/web.git",
            "https://user@github.com/acme/web.git",
            "ssh://git:secret@example.invalid/acme/a",
        ] {
            assert_eq!(
                check_repository_url(url),
                Err(InvalidRepositoryUrl),
                "{url}"
            );
        }
    }
}
