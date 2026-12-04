//! The orchestrator's project registry (#2126, FR-005, FR-006, FR-023): which token a project
//! uses. Pure rules only; the SQL rows and the service live in the daemon crate.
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
