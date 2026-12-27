//! Deliver a prompt to a structured session (#2061 M3a).
//!
//! Only a session the daemon has, and only a structured one, takes a prompt. Why the daemon
//! refuses one it was given is its own to say (BUG-2216).

use std::future::Future;

use micold_core::platform::protocol::messages::{CatalogSnapshot, ProjectSnapshot, SessionSummary};
use micold_core::sessions::session::SessionId;
use micold_core::sessions::structured::attachment::ImageAttachment;

use super::host::{find_session, no_session, SessionHost};
use crate::fleet::directory::ApiError;

/// What prompting a session asks of its daemon.
pub(crate) trait PromptHost: SessionHost {
    /// BUG-2222: give a session nothing hosts its credential again before it is resumed.
    fn hold_before_resume(
        &self,
        link: &mut Self::Link,
        daemon: &str,
        project: &ProjectSnapshot,
        summary: &SessionSummary,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;

    /// Send the message, and wait for the daemon to take or refuse it.
    fn deliver(
        &self,
        link: &mut Self::Link,
        session: SessionId,
        text: String,
        images: Vec<ImageAttachment>,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;
}

/// The summary of session `session` in `catalog`, with its project, refusing a terminal session
/// `not_structured`.
pub(crate) fn structured_session<'c>(
    catalog: &'c CatalogSnapshot,
    session: &str,
) -> Result<(&'c ProjectSnapshot, &'c SessionSummary), ApiError> {
    let found = find_session(catalog, session).ok_or_else(|| no_session(session))?;
    if found.1.kind.is_terminal() {
        return Err(ApiError::refused(
            "not_structured",
            "a terminal session takes no prompt or permission answer; open_terminal streams its input",
        ));
    }
    Ok(found)
}

/// Deliver `text` and `images` to `session`.
pub(crate) async fn run<H: PromptHost>(
    host: &H,
    daemon: &str,
    session: &str,
    text: &str,
    images: Vec<ImageAttachment>,
) -> Result<(), ApiError> {
    // A session nothing hosts is resumed first (BUG-2216): allow for its start.
    let (mut link, catalog) = host.open(daemon).await?;
    let (project, summary) = structured_session(&catalog, session)?;
    host.hold_before_resume(&mut link, daemon, project, summary)
        .await?;
    host.deliver(&mut link, summary.id, text.to_owned(), images)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::host::fixtures::{catalog, id, session};
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::WireLifecycle;
    use micold_core::sessions::session::SessionKind;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Vec<String>>);

    impl SessionHost for Host {
        type Link = ();

        async fn open(&self, _: &str) -> Result<((), CatalogSnapshot), ApiError> {
            let lifecycle = WireLifecycle::Running;
            let sessions = vec![
                session(1, None, SessionKind::Structured, lifecycle.clone()),
                session(2, None, SessionKind::Terminal, lifecycle),
            ];
            Ok(((), catalog(sessions)))
        }
    }

    impl PromptHost for Host {
        async fn hold_before_resume(
            &self,
            _: &mut (),
            _: &str,
            _: &ProjectSnapshot,
            _: &SessionSummary,
        ) -> Result<(), ApiError> {
            self.0.lock().unwrap().push("hold".into());
            Ok(())
        }

        async fn deliver(
            &self,
            _: &mut (),
            _: SessionId,
            text: String,
            _: Vec<ImageAttachment>,
        ) -> Result<(), ApiError> {
            self.0.lock().unwrap().push(text);
            Ok(())
        }
    }

    #[tokio::test]
    async fn only_a_structured_session_the_daemon_has_takes_a_prompt() {
        let host = Host::default();
        let prompt = |n: u128| {
            let session = id(n).to_string();
            let host = &host;
            async move { run(host, "d", &session, "hi", Vec::new()).await }
        };
        assert_eq!(
            prompt(2).await.unwrap_err().reason.as_deref(),
            Some("not_structured")
        );
        assert_eq!(prompt(9).await.unwrap_err().code, ErrorCode::NotFound);
        assert!(host.0.lock().unwrap().is_empty(), "nothing was sent");
        prompt(1).await.unwrap();
        assert_eq!(*host.0.lock().unwrap(), ["hold", "hi"]);
    }
}
