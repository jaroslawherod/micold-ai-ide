//! Remove a GitHub token of the orchestrator (#2126 M5b, FR-010).
//!
//! A token that projects use goes only once the user confirmed it. Work in hand then loses it: its
//! git fails naming the token.

use std::future::Future;

use micold_core::platform::client_api::messages::GithubTokenRow;

use super::host::TokenHolders;
use super::tokens::TokenFailure;

/// What removing a token asks of the token store.
pub(crate) trait RemoveStore: TokenHolders {
    /// Remove `token`, asked for by `actor`; every token left. `ConfirmRequired` while projects use
    /// it and `confirm` is not given.
    fn remove(
        &self,
        actor: &str,
        token: &str,
        confirm: bool,
    ) -> impl Future<Output = Result<Vec<GithubTokenRow>, TokenFailure>> + Send;
}

/// Remove `token`, and take it from the work that holds it.
pub(crate) async fn run<H: RemoveStore>(
    host: &H,
    actor: &str,
    token: &str,
    confirm: bool,
) -> Result<Vec<GithubTokenRow>, TokenFailure> {
    let rows = host.remove(actor, token, confirm).await?;
    host.tell_holders(token, None).await;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::access::scoped_credential::SecretToken;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Vec<String>>);

    impl TokenHolders for Host {
        async fn tell_holders(&self, token: &str, value: Option<SecretToken>) {
            assert!(value.is_none());
            self.0.lock().unwrap().push(token.to_owned());
        }
    }

    impl RemoveStore for Host {
        async fn remove(
            &self,
            _: &str,
            _: &str,
            confirm: bool,
        ) -> Result<Vec<GithubTokenRow>, TokenFailure> {
            match confirm {
                true => Ok(Vec::new()),
                false => Err(TokenFailure::ConfirmRequired(vec!["shop".into()])),
            }
        }
    }

    #[tokio::test]
    async fn work_in_hand_keeps_a_token_whose_removal_was_not_confirmed() {
        let host = Host::default();
        let asked = run(&host, "me", "t", false).await;
        assert!(matches!(asked, Err(TokenFailure::ConfirmRequired(_))));
        assert!(host.0.lock().unwrap().is_empty());
        run(&host, "me", "t", true).await.unwrap();
        assert_eq!(*host.0.lock().unwrap(), ["t"]);
    }
}
