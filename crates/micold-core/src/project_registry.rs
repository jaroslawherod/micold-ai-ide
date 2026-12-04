//! The orchestrator's project registry (#2126, FR-005, FR-006, FR-023): a project's entry (identity,
//! repository, git identity, token mapping, placements), which token it uses and which daemon runs
//! its work. Pure rules only; the SQL rows and the service live in the daemon crate.
//!
//! `ProjectTokenChoice`, not `TokenChoice`, which is `scoped_credential::token_choice`'s.

use crate::github_token_store::{TokenId, TokenOwner};

/// The token a project would use (FR-006). Only [`Mapped`](Self::Mapped) and
/// [`ByOwner`](Self::ByOwner) name a token that may be handed over; `Ambiguous` and `None` cannot
/// become a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectTokenChoice {
    /// The project's explicit mapping, to a token that exists.
    Mapped(TokenId),
    /// The one token whose declared owner is the repository's owner.
    ByOwner(TokenId),
    /// Two or more tokens declare the repository's owner and there is no mapping: none is chosen,
    /// and the client shows these.
    Ambiguous(Vec<TokenId>),
    /// No mapping and no owner match.
    None,
}

/// A stored token as the choice sees it.
#[derive(Debug, Clone, Copy)]
pub struct TokenCandidate<'a> {
    /// Its id.
    pub id: &'a TokenId,
    /// Its declared owner, if any.
    pub owner: Option<&'a TokenOwner>,
}

/// The token for a project mapped to `mapped` (if any) whose repository is owned by `repo_owner`
/// (if known), among `tokens`: the mapping when its token exists; else the one token whose owner
/// equals `repo_owner` ignoring ASCII case; else `Ambiguous` for two or more such tokens, or
/// `None`. There is no default token.
pub fn choose_project_token(
    mapped: Option<&TokenId>,
    repo_owner: Option<&str>,
    tokens: &[TokenCandidate<'_>],
) -> ProjectTokenChoice {
    if let Some(id) = mapped.filter(|id| tokens.iter().any(|t| t.id == *id)) {
        return ProjectTokenChoice::Mapped(id.clone());
    }
    let Some(repo_owner) = repo_owner else {
        return ProjectTokenChoice::None;
    };
    let mut owners: Vec<TokenId> = tokens
        .iter()
        .filter(|t| t.owner.is_some_and(|o| o.matches(repo_owner)))
        .map(|t| t.id.clone())
        .collect();
    match owners.len() {
        0 => ProjectTokenChoice::None,
        1 => ProjectTokenChoice::ByOwner(owners.remove(0)),
        _ => {
            owners.sort();
            ProjectTokenChoice::Ambiguous(owners)
        }
    }
}

#[cfg(test)]
mod registry_tests {
    use super::*;

    #[test]
    fn a_remote_identity_derives_forge_owner_repository_and_name() {
        let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme-org/app").unwrap());
        assert_eq!(entry.forge.as_deref(), Some("github.com"));
        assert_eq!(entry.repo_owner.as_deref(), Some("acme-org"));
        assert_eq!(entry.repo_name.as_deref(), Some("app"));
        assert_eq!(entry.name, "app");
        assert_eq!(entry.key(), "remote:github.com/acme-org/app");
        assert!(entry.placements.is_empty() && entry.token.is_none() && entry.git_identity.is_none());
    }

    #[test]
    fn a_local_or_override_identity_has_no_forge_and_is_named_by_its_value() {
        let local = ProjectEntry::new(ProjectIdentity::new("local:d1:/srv/proj").unwrap());
        assert_eq!((local.forge, local.repo_owner, local.repo_name), (None, None, None));
        assert_eq!(local.name, "proj");
        let over = ProjectEntry::new(ProjectIdentity::new("override:team-x").unwrap());
        assert_eq!(over.name, "team-x");
        assert_eq!(over.repo_owner, None);
    }

    #[test]
    fn a_git_identity_needs_a_name_and_an_email() {
        let ok = GitIdentity::new(" Ada ", "ada@example.org").unwrap();
        assert_eq!((ok.name.as_str(), ok.email.as_str()), ("Ada", "ada@example.org"));
        assert_eq!(GitIdentity::new("", "a@b"), Err(GitIdentityError::Name));
        assert_eq!(GitIdentity::new("A\nB", "a@b"), Err(GitIdentityError::Name));
        assert_eq!(GitIdentity::new("Ada", "nobody"), Err(GitIdentityError::Email));
        assert_eq!(GitIdentity::new("Ada", "a b@c"), Err(GitIdentityError::Email));
    }

    fn placed(daemons: &[&str]) -> ProjectEntry {
        let mut entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
        entry.placements = daemons
            .iter()
            .map(|d| Placement { daemon: (*d).to_owned(), path: format!("/srv/{d}") })
            .collect();
        entry
    }

    fn load(id: &str, online: bool, sessions: usize) -> DaemonLoad<'_> {
        DaemonLoad { id, online, sessions }
    }

    #[test]
    fn an_explicit_daemon_that_is_a_placement_wins() {
        let entry = placed(&["d1", "d2"]);
        let daemons = [load("d1", true, 0), load("d2", true, 9)];
        assert_eq!(pick_daemon(&entry, Some("d2"), &daemons), Ok("d2".to_owned()));
    }

    #[test]
    fn an_explicit_daemon_that_is_not_a_placement_is_ignored() {
        let entry = placed(&["d1"]);
        let daemons = [load("d1", true, 3), load("d9", true, 0)];
        assert_eq!(pick_daemon(&entry, Some("d9"), &daemons), Ok("d1".to_owned()));
    }

    #[test]
    fn the_online_placement_with_the_fewest_sessions_is_picked_and_ties_go_by_id() {
        let entry = placed(&["d3", "d1", "d2"]);
        let daemons = [load("d1", true, 2), load("d2", false, 0), load("d3", true, 1)];
        assert_eq!(pick_daemon(&entry, None, &daemons), Ok("d3".to_owned()));
        let tied = [load("d3", true, 1), load("d1", true, 1), load("d2", true, 4)];
        assert_eq!(pick_daemon(&entry, None, &tied), Ok("d1".to_owned()));
    }

    #[test]
    fn no_placement_online_refuses_naming_the_project() {
        let entry = placed(&["d1"]);
        let refused = Err(NoDaemonOnline { project: "app".to_owned() });
        assert_eq!(pick_daemon(&entry, None, &[load("d1", false, 0)]), refused);
        assert_eq!(pick_daemon(&entry, Some("d1"), &[]), refused);
        assert_eq!(pick_daemon(&placed(&[]), None, &[load("d1", true, 0)]), refused);
        assert_eq!(refused.unwrap_err().code(), "no_daemon_online");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(text: &str) -> TokenOwner {
        TokenOwner::parse(Some(text)).unwrap().unwrap()
    }

    #[test]
    fn a_mapping_to_an_existing_token_wins_over_an_owner_match() {
        let (a, b) = (TokenId::generate(), TokenId::generate());
        let acme = owner("acme");
        let tokens = [
            TokenCandidate {
                id: &a,
                owner: Some(&acme),
            },
            TokenCandidate {
                id: &b,
                owner: None,
            },
        ];
        assert_eq!(
            choose_project_token(Some(&b), Some("acme"), &tokens),
            ProjectTokenChoice::Mapped(b.clone())
        );
    }

    #[test]
    fn a_mapping_to_a_removed_token_falls_back_to_the_owner_rule() {
        let (a, gone) = (TokenId::generate(), TokenId::generate());
        let acme = owner("acme");
        let tokens = [TokenCandidate {
            id: &a,
            owner: Some(&acme),
        }];
        assert_eq!(
            choose_project_token(Some(&gone), Some("acme"), &tokens),
            ProjectTokenChoice::ByOwner(a.clone())
        );
    }

    #[test]
    fn the_owner_matches_ignoring_case_and_a_token_without_owner_never_matches() {
        let (a, b) = (TokenId::generate(), TokenId::generate());
        let acme = owner("Acme-Org");
        let tokens = [
            TokenCandidate {
                id: &a,
                owner: Some(&acme),
            },
            TokenCandidate {
                id: &b,
                owner: None,
            },
        ];
        assert_eq!(
            choose_project_token(None, Some("acme-org"), &tokens),
            ProjectTokenChoice::ByOwner(a.clone())
        );
        assert_eq!(
            choose_project_token(None, Some("other"), &tokens),
            ProjectTokenChoice::None
        );
        assert_eq!(
            choose_project_token(None, None, &tokens),
            ProjectTokenChoice::None
        );
    }

    #[test]
    fn two_tokens_of_one_owner_and_no_mapping_choose_none() {
        let (a, b) = (TokenId::generate(), TokenId::generate());
        let (x, y) = (owner("acme"), owner("ACME"));
        let tokens = [
            TokenCandidate {
                id: &a,
                owner: Some(&x),
            },
            TokenCandidate {
                id: &b,
                owner: Some(&y),
            },
        ];
        let mut both = vec![a.clone(), b.clone()];
        both.sort();
        assert_eq!(
            choose_project_token(None, Some("acme"), &tokens),
            ProjectTokenChoice::Ambiguous(both)
        );
    }
}
