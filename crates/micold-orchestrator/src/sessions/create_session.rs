//! Create and start a session in a location (#2061 FR-001).
//!
//! What can be refused is refused before the location's task is ordered: the kind, the provider,
//! a permission mode or model the session cannot take, and what the daemon is too old for.

use std::future::Future;

use micold_core::coordination::coordinator::SessionPicks;
use micold_core::coordination::work_order::{TaskId, CAP_PERMISSION_AUTO};
use micold_core::platform::client_api::messages::{ClientPermissionMode, NewSessionKind};
use micold_core::platform::protocol::messages::{ClientMsg, ProjectSnapshot};
use micold_core::platform::protocol::version::MODEL_AT_CREATE_PROTOCOL_VERSION;
use micold_core::sessions::session::{AiCli, ModeRefusal, SessionId};
use micold_core::sessions::structured::effort::EffortChoice;
use micold_core::sessions::structured::model::{ModelChoice, ModelName};

use super::end_session::TaskRelease;
use crate::fleet::directory::{find_location, provider_id, ApiError, CreateOptions, REQ};

/// The first protocol version whose `SessionCreate` carries `first_prompt` (#2061 M6c3).
const FIRST_PROMPT_PROTOCOL_VERSION: u32 = 102;

/// What creating a session asks of its daemon and of the orchestrator.
pub(crate) trait CreateHost: TaskRelease {
    /// Why `daemon`'s version gets no new session (#1957 FR-007a).
    fn version_refusal(&self, daemon: &str) -> impl Future<Output = Option<String>> + Send;

    /// Refuse `Auto` for a daemon that cannot run it.
    fn check_auto_capability(
        &self,
        daemon: &str,
        mode: Option<ClientPermissionMode>,
    ) -> Result<(), ApiError>;

    /// Whether `daemon`'s protocol is older than `version`.
    fn predates(&self, daemon: &str, version: u32) -> bool;

    /// Whether `daemon` announced `capability`.
    fn announced(&self, daemon: &str, capability: &str) -> bool;

    /// The part of `picks` that `daemon` takes.
    fn sendable(&self, daemon: &str, picks: SessionPicks) -> SessionPicks;

    /// Order the location's task, with the project's credentials, ahead of the create.
    fn hold_new(
        &self,
        link: &mut Self::Link,
        daemon: &str,
        project: &str,
        found: &ProjectSnapshot,
        dir: &str,
    ) -> impl Future<Output = Result<Option<TaskId>, ApiError>> + Send;

    /// Send the `SessionCreate` `request`, and wait for the session it made.
    fn start(
        &self,
        link: &mut Self::Link,
        request: &ClientMsg,
    ) -> impl Future<Output = Result<SessionId, ApiError>> + Send;

    /// Research R3: replace the CLI the create started by a login shell.
    fn open_login_shell(
        &self,
        link: &mut Self::Link,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;

    /// Note a new structured session as a unit's.
    fn record_unit(
        &self,
        daemon: &str,
        identity: &str,
        dir: &str,
        session: &str,
    ) -> impl Future<Output = ()> + Send;
}

/// Create a session of `kind` at `location` of `project` on `daemon`; its id.
pub(crate) async fn run<H: CreateHost>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
    kind: &NewSessionKind,
    options: CreateOptions<'_>,
) -> Result<String, ApiError> {
    let CreateOptions {
        structured,
        prompt,
        permission_mode,
        model,
        picks,
        flow,
    } = options;
    if structured == Some(true) && *kind == NewSessionKind::Terminal {
        return Err(ApiError::refused(
            "not_structured",
            micold_core::sessions::session::KindRefusal::PlainShell.to_string(),
        ));
    }
    // #1957 FR-007a: a provisioned daemon the orchestrator refused for its version gets no session.
    if let Some(why) = host.version_refusal(daemon).await {
        return Err(ApiError::refused("version_mismatch", why));
    }
    let provider = match kind {
        NewSessionKind::Terminal => AiCli::default(),
        NewSessionKind::Provider(name) => named_provider(name)
            .ok_or_else(|| ApiError::refused("unknown_provider", format!("no provider {name}")))?,
    };
    // #2225 FR-001, FR-003, FR-005: the core resolves the kind; omitted is structured for
    // Claude Code.
    let resolved = match kind {
        NewSessionKind::Terminal => Ok(micold_core::sessions::session::SessionKind::Terminal),
        NewSessionKind::Provider(_) => {
            micold_core::sessions::session::resolve_new_kind(Some(provider), structured)
        }
    };
    // A refused explicit `true` still counts as asking for structured below, so a mode on it
    // is refused with the mode sentence first (#2206 FR-007).
    let structured = resolved.as_ref().map_or(true, |k| {
        *k == micold_core::sessions::session::SessionKind::Structured
    });
    // #2206 FR-007: only a structured session has a permission mode; the sentence is 942
    // FR-018's.
    if permission_mode.is_some()
        && (!structured || *kind == NewSessionKind::Terminal || provider != AiCli::ClaudeCode)
    {
        return Err(ApiError::refused(
            "not_structured",
            ModeRefusal::NotStructured.to_string(),
        ));
    }
    // #1737 M2: a model is a structured Claude Code session's; a bad name is refused as
    // `set_model` refuses it.
    let model = match model.map(ModelName::parse).transpose() {
        Ok(name) => name.map_or(ModelChoice::Default, ModelChoice::Named),
        Err(e) => return Err(ApiError::refused("invalid_model", e.to_string())),
    };
    if !model.is_default()
        && (!structured || *kind == NewSessionKind::Terminal || provider != AiCli::ClaudeCode)
    {
        return Err(ApiError::refused(
            "not_structured",
            "a model can be chosen only for a structured Claude Code session",
        ));
    }
    resolved.map_err(|refusal| ApiError::refused("not_structured", refusal.to_string()))?;
    host.check_auto_capability(daemon, permission_mode)?;
    if !model.is_default() && host.predates(daemon, MODEL_AT_CREATE_PROTOCOL_VERSION) {
        return Err(ApiError::refused(
                "daemon_outdated",
                "this daemon is too old to start a session on a chosen model; update it, or pick the model after the session starts",
            ));
    }
    let picks = picks
        .filter(|_| {
            structured && *kind != NewSessionKind::Terminal && provider == AiCli::ClaudeCode
        })
        .map(|picks| host.sendable(daemon, picks.clone()));
    let (model, effort) = match picks {
        Some(picks) => (picks.model, picks.effort),
        None => (model, EffortChoice::Default),
    };
    let first_prompt = prompt
        .filter(|p| *kind != NewSessionKind::Terminal && !p.trim().is_empty())
        .map(str::to_owned);
    if first_prompt.is_some() && host.predates(daemon, FIRST_PROMPT_PROTOCOL_VERSION) {
        return Err(ApiError::refused(
                "daemon_outdated",
                "this daemon is too old to type a first prompt; update it, or create the session without one",
            ));
    }
    let (mut conversation, catalog) = host.open(daemon).await?;
    let (found, dir, _) = find_location(&catalog, project, location)?;
    // #2126 M6 (FR-008, FR-011): the session's git asks its location's task for the project's
    // token. Everything that can refuse the create is checked above, before the order (review
    // A F1); the daemon ends the task when its location has no session left, a failed create
    // included, and `EndTask` below only says so again (review A F2).
    let task = host
        .hold_new(&mut conversation, daemon, project, found, dir)
        .await?;
    let request = ClientMsg::SessionCreate {
        req: REQ,
        project: found.path.clone(),
        worktree_dir: dir.to_owned(),
        provider,
        // The web client's "New session" is an explicit request (FR-015): it adds a session
        // beside one already at the location instead of being refused as `occupied`.
        allow_additional_session: true,
        kind: if structured {
            micold_core::sessions::session::SessionKind::Structured
        } else {
            micold_core::sessions::session::SessionKind::Terminal
        },
        // #2206 FR-005: an explicit mode is kept; a structured Claude session that named none
        // starts in Auto when its daemon announces `permission-auto/1`, else in Default.
        permission_mode: permission_mode.map(Into::into).unwrap_or_else(|| {
            if structured
                && provider == AiCli::ClaudeCode
                && host.announced(daemon, CAP_PERMISSION_AUTO)
            {
                micold_core::sessions::session::PermissionMode::Auto
            } else {
                micold_core::sessions::session::PermissionMode::default()
            }
        }),
        // A plain terminal runs a shell, not the CLI the prompt is for (#2061 M6c3).
        first_prompt,
        model,
        effort,
        flow: flow.cloned(),
    };
    let created = host.start(&mut conversation, &request).await;
    let created = match created {
        Ok(created) => created,
        Err(refused) => {
            if let Some(task) = task {
                let vacant = !found
                    .sessions
                    .iter()
                    .any(|s| s.worktree_dir.as_deref().unwrap_or("") == dir);
                host.release(&mut conversation, daemon, task, vacant);
            }
            return Err(refused);
        }
    };
    if *kind == NewSessionKind::Terminal {
        host.open_login_shell(&mut conversation, created).await?;
    }
    if structured && *kind != NewSessionKind::Terminal {
        host.record_unit(daemon, found.identity.as_str(), dir, &created.to_string())
            .await;
    }
    Ok(created.to_string())
}

/// The provider a client asked for by its wire id, among those on offer (#2740: not Antigravity
/// before its sign-in, T027).
fn named_provider(name: &str) -> Option<AiCli> {
    micold_core::sessions::provider::offered().find(|cli| provider_id(*cli) == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2740: a client cannot create a session on Antigravity by name before T027.
    #[test]
    fn a_provider_is_not_found_by_name_until_it_is_offered() {
        assert_eq!(
            named_provider(&provider_id(AiCli::ClaudeCode)),
            Some(AiCli::ClaudeCode)
        );
        assert_eq!(named_provider(&provider_id(AiCli::Antigravity)), None);
    }

    use crate::sessions::host::fixtures::{catalog, id};
    use crate::sessions::host::SessionHost;
    use micold_core::platform::protocol::messages::CatalogSnapshot;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host {
        outdated: bool,
        fails: bool,
        log: Mutex<Vec<String>>,
    }

    impl Host {
        fn note(&self, line: impl Into<String>) {
            self.log.lock().unwrap().push(line.into());
        }
    }

    impl SessionHost for Host {
        type Link = ();

        async fn open(&self, _: &str) -> Result<((), CatalogSnapshot), ApiError> {
            self.note("open");
            Ok(((), catalog(Vec::new())))
        }
    }

    impl TaskRelease for Host {
        fn takes_task_tokens(&self, _: &str) -> bool {
            true
        }

        fn release(&self, _: &mut (), _: &str, _: TaskId, vacant: bool) {
            self.note(format!("release {vacant}"));
        }
    }

    impl CreateHost for Host {
        async fn version_refusal(&self, _: &str) -> Option<String> {
            None
        }

        fn check_auto_capability(
            &self,
            _: &str,
            _: Option<ClientPermissionMode>,
        ) -> Result<(), ApiError> {
            Ok(())
        }

        fn predates(&self, _: &str, _: u32) -> bool {
            self.outdated
        }

        fn announced(&self, _: &str, _: &str) -> bool {
            false
        }

        fn sendable(&self, _: &str, picks: SessionPicks) -> SessionPicks {
            picks
        }

        async fn hold_new(
            &self,
            _: &mut (),
            _: &str,
            project: &str,
            _: &ProjectSnapshot,
            _: &str,
        ) -> Result<Option<TaskId>, ApiError> {
            self.note("hold");
            let location = crate::fleet::directory::location_id(project, Some(""));
            Ok(Some(TaskId::for_location(&location)))
        }

        async fn start(&self, _: &mut (), _: &ClientMsg) -> Result<SessionId, ApiError> {
            self.note("start");
            match self.fails {
                true => Err(ApiError::refused("occupied", "no")),
                false => Ok(id(7)),
            }
        }

        async fn open_login_shell(&self, _: &mut (), _: SessionId) -> Result<(), ApiError> {
            self.note("shell");
            Ok(())
        }

        async fn record_unit(&self, _: &str, _: &str, _: &str, _: &str) {
            self.note("unit");
        }
    }

    async fn create(
        host: &Host,
        kind: &NewSessionKind,
        options: CreateOptions<'_>,
    ) -> Result<String, ApiError> {
        let project = crate::fleet::directory::project_id(&catalog(Vec::new()).projects[0]);
        let location = format!("{project}#");
        run(host, "d", &project, &location, kind, options).await
    }

    #[tokio::test]
    async fn what_a_session_cannot_take_is_refused_before_anything_is_ordered() {
        let claude = NewSessionKind::Provider(provider_id(AiCli::ClaudeCode));
        let terminal = NewSessionKind::Terminal;
        let unknown = NewSessionKind::Provider("nope".into());
        let structured = CreateOptions {
            structured: Some(true),
            ..CreateOptions::default()
        };
        let mode = CreateOptions {
            permission_mode: Some(ClientPermissionMode::Plan),
            ..CreateOptions::default()
        };
        let model = CreateOptions {
            model: Some("sonnet"),
            ..CreateOptions::default()
        };
        let prompt = CreateOptions {
            prompt: Some("go"),
            ..CreateOptions::default()
        };
        for (kind, options, outdated, reason) in [
            (&terminal, structured, false, "not_structured"),
            (
                &unknown,
                CreateOptions::default(),
                false,
                "unknown_provider",
            ),
            (&terminal, mode, false, "not_structured"),
            (&terminal, model, false, "not_structured"),
            (&claude, model, true, "daemon_outdated"),
            (&claude, prompt, true, "daemon_outdated"),
        ] {
            let host = Host {
                outdated,
                ..Host::default()
            };
            let refused = create(&host, kind, options).await.unwrap_err();
            assert_eq!(refused.reason.as_deref(), Some(reason));
            assert!(host.log.lock().unwrap().is_empty(), "{reason}");
        }
    }

    #[tokio::test]
    async fn a_refused_create_releases_the_task_and_a_terminal_gets_a_shell() {
        let host = Host {
            fails: true,
            ..Host::default()
        };
        let kind = NewSessionKind::Terminal;
        assert!(create(&host, &kind, CreateOptions::default())
            .await
            .is_err());
        assert_eq!(
            *host.log.lock().unwrap(),
            ["open", "hold", "start", "release true"]
        );
        let host = Host::default();
        create(&host, &kind, CreateOptions::default())
            .await
            .unwrap();
        assert_eq!(
            *host.log.lock().unwrap(),
            ["open", "hold", "start", "shell"]
        );
    }
}
