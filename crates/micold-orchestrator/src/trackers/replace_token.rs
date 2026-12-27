//! Replace the value of a GitHub token of the orchestrator (#2126 M5b, FR-010).
//!
//! Work in hand holds the old value: once the new one is stored, every daemon that holds the token
//! is handed it, before that work's next git command.

use std::future::Future;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::platform::client_api::messages::GithubTokenRow;
use micold_core::platform::protocol::messages::SecretText;

use super::host::TokenHolders;
use super::tokens::TokenFailure;

/// The change that is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replacement {
    /// The token's id.
    pub(crate) token: String,
    /// Its new value.
    pub(crate) value: SecretText,
    /// Whose repositories it is for.
    pub(crate) owner: Option<String>,
}

/// What replacing a token asks of the token store.
pub(crate) trait ReplaceStore: TokenHolders {
    /// Store `change`, asked for by `actor`; every token after it.
    fn replace(
        &self,
        actor: &str,
        change: Replacement,
    ) -> impl Future<Output = Result<Vec<GithubTokenRow>, TokenFailure>> + Send;
}

/// Store `change` and hand it to the work that holds the token.
pub(crate) async fn run<H: ReplaceStore>(
    host: &H,
    actor: &str,
    change: Replacement,
) -> Result<Vec<GithubTokenRow>, TokenFailure> {
    let token = change.token.clone();
    let value = SecretToken::new(change.value.expose().trim());
    let rows = host.replace(actor, change).await?;
    host.tell_holders(&token, Some(value)).await;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Vec<(String, Option<SecretToken>)>>);

    impl TokenHolders for Host {
        async fn tell_holders(&self, token: &str, value: Option<SecretToken>) {
            self.0.lock().unwrap().push((token.to_owned(), value));
        }
    }

    impl ReplaceStore for Host {
        async fn replace(
            &self,
            _: &str,
            change: Replacement,
        ) -> Result<Vec<GithubTokenRow>, TokenFailure> {
            match change.token.as_str() {
                "known" => Ok(Vec::new()),
                _ => Err(TokenFailure::UnknownToken),
            }
        }
    }

    #[tokio::test]
    async fn work_in_hand_gets_the_trimmed_value_only_once_it_is_stored() {
        let host = Host::default();
        let change = |token: &str| Replacement {
            token: token.into(),
            value: SecretText::new(" new\n"),
            owner: None,
        };
        assert!(run(&host, "me", change("gone")).await.is_err());
        assert!(host.0.lock().unwrap().is_empty());
        run(&host, "me", change("known")).await.unwrap();
        let told = host.0.lock().unwrap();
        assert_eq!(*told, [("known".into(), Some(SecretToken::new("new")))]);
    }
}
