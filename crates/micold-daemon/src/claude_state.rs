//! The daemon's Claude Code sign-in state (#1952, FR-005, FR-006, FR-010, FR-011).
//!
//! One check runs `claude auth status` with a 10 s timeout and reads the signed-in flag and the
//! method from its JSON output, nothing else: the output also names the account, and that is
//! dropped at the parse and never held, logged or sent. At most one check runs at a time; a
//! request that arrives while one runs joins it. A session start never awaits a check: it only
//! asks the background loop ([`run`]) for one through [`ClaudeStateHub::trigger`].

use std::ffi::OsString;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use micold_core::claude_state::{
    ClaudeMethod, ClaudeSignIn, ClaudeStateReport, ClaudeUnknownReason,
};
use micold_core::protocol::messages::DaemonMsg;
use tokio::sync::{watch, Notify};

use crate::state::DaemonState;

/// How long a check may run before it reports "timed out".
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// What one check runs.
#[derive(Debug, Clone)]
pub struct Probe {
    /// The program, looked up on `PATH` unless it has a directory.
    pub program: OsString,
    /// Variables added to the daemon's own environment: the provider launch environment, so the
    /// check sees what a Claude Code session of this daemon sees.
    pub env: Vec<(String, String)>,
    /// How long it may run.
    pub timeout: Duration,
    /// The provider route the daemon's configuration selects, if any.
    pub configured: Option<ClaudeMethod>,
}

impl Probe {
    /// The check of `claude` with `env`, under [`CHECK_TIMEOUT`].
    #[must_use]
    pub fn claude(env: Vec<(String, String)>, configured: Option<ClaudeMethod>) -> Self {
        Self {
            program: OsString::from("claude"),
            env,
            timeout: CHECK_TIMEOUT,
            configured,
        }
    }
}

/// Whether a structured event is a start the CLI answered with `authentication_failed`: it asks
/// for a sign-in check (#1952, FR-005).
pub fn asks_for_check(event: &micold_core::structured::StructuredEvent) -> bool {
    matches!(
        event,
        micold_core::structured::StructuredEvent::Assistant { error: Some(error), .. }
            if error == "authentication_failed"
    )
}

pub(crate) fn now() -> u64 {
    micold_core::unix_time::unix_secs()
}

fn unknown(
    reason: ClaudeUnknownReason,
    method: Option<ClaudeMethod>,
    checked_at: u64,
) -> ClaudeStateReport {
    ClaudeStateReport {
        state: ClaudeSignIn::Unknown,
        method,
        reason: Some(reason),
        checked_at,
    }
}

/// The report `stdout` of `claude auth status` states, or `None` when it is not the expected
/// object. Reads `loggedIn`, `authMethod` and `apiProvider` only.
#[must_use]
pub fn parse(stdout: &str, checked_at: u64) -> Option<ClaudeStateReport> {
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
    let logged_in = value.get("loggedIn")?.as_bool()?;
    let field = |name: &str| value.get(name).and_then(serde_json::Value::as_str);
    let method = if logged_in {
        match (field("authMethod"), field("apiProvider")) {
            (Some("claude.ai"), _) => Some(ClaudeMethod::OwnSignIn),
            (_, Some("bedrock")) => Some(ClaudeMethod::Bedrock),
            (_, Some("vertex")) => Some(ClaudeMethod::Vertex),
            (_, Some("foundry")) => Some(ClaudeMethod::Foundry),
            (Some("api_key" | "apiKey"), _) => Some(ClaudeMethod::ApiKey),
            _ => None,
        }
    } else {
        None
    };
    Some(ClaudeStateReport {
        state: if logged_in {
            ClaudeSignIn::SignedIn
        } else {
            ClaudeSignIn::SignedOut
        },
        method,
        reason: None,
        checked_at,
    })
}

/// Run one check. A failure to learn the state is `unknown` with the reason, never signed in; a
/// configured provider route that could not be verified keeps its method (T011).
pub async fn run_probe(probe: &Probe) -> ClaudeStateReport {
    let mut command = tokio::process::Command::new(&probe.program);
    // The environment a session starts from, not the daemon's own, so the check sees what a
    // session sees (a stray `ANTHROPIC_API_KEY` in the daemon's environment must not count).
    crate::supervisor::apply_session_base(command.as_std_mut());
    command
        .args(["auth", "status"])
        .envs(probe.env.iter().map(|(k, v)| (k, v)))
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let outcome = tokio::time::timeout(probe.timeout, command.output()).await;
    let at = now();
    let failed = |reason| match probe.configured {
        Some(method) if reason != ClaudeUnknownReason::NotInstalled => unknown(
            ClaudeUnknownReason::ProviderRouteNotVerifiable,
            Some(method),
            at,
        ),
        _ => unknown(reason, None, at),
    };
    match outcome {
        Err(_) => failed(ClaudeUnknownReason::TimedOut),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            failed(ClaudeUnknownReason::NotInstalled)
        }
        Ok(Err(_)) => failed(ClaudeUnknownReason::UnrecognisedOutput),
        Ok(Ok(output)) => {
            let text = String::from_utf8_lossy(&output.stdout);
            parse(&text, at).unwrap_or_else(|| failed(ClaudeUnknownReason::UnrecognisedOutput))
        }
    }
}

/// The last report, the check in flight and the request line of the background loop.
#[derive(Debug, Default)]
pub struct ClaudeStateHub {
    last: Mutex<Option<ClaudeStateReport>>,
    inflight: Mutex<Option<watch::Receiver<Option<ClaudeStateReport>>>>,
    trigger: Arc<Notify>,
}

impl ClaudeStateHub {
    /// The last report, or `None` before the first check ends.
    #[must_use]
    pub fn current(&self) -> Option<ClaudeStateReport> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The message that states the current state: "not checked" before the first check ends.
    #[must_use]
    pub fn message(&self) -> DaemonMsg {
        DaemonMsg::ClaudeState {
            report: self
                .current()
                .unwrap_or_else(ClaudeStateReport::not_reported),
        }
    }

    /// The line a session start rings to ask for a check; it never waits for the answer.
    #[must_use]
    pub fn trigger(&self) -> Arc<Notify> {
        Arc::clone(&self.trigger)
    }

    /// Run a check with `probe`, or join the one in flight. The flag is true for the call that
    /// started the check.
    pub async fn refresh(self: &Arc<Self>, probe: Probe) -> (ClaudeStateReport, bool) {
        let (mut rx, leader) = {
            let mut inflight = self.inflight.lock().unwrap_or_else(PoisonError::into_inner);
            match &*inflight {
                Some(rx) => (rx.clone(), false),
                None => {
                    let (tx, rx) = watch::channel(None);
                    *inflight = Some(rx.clone());
                    let hub = Arc::clone(self);
                    // Detached: a caller that goes away does not strand the ones that joined.
                    tokio::spawn(async move {
                        // Clears the slot even if the probe panics, so a later check can run.
                        let _clear = ClearInflight(Arc::clone(&hub));
                        let report = run_probe(&probe).await;
                        *hub.last.lock().unwrap_or_else(PoisonError::into_inner) =
                            Some(report.clone());
                        drop(_clear);
                        let _ = tx.send(Some(report));
                    });
                    (rx, true)
                }
            }
        };
        let report = rx
            .wait_for(Option::is_some)
            .await
            .ok()
            .and_then(|held| held.clone())
            .unwrap_or_else(ClaudeStateReport::not_reported);
        (report, leader)
    }
}

/// Empties the in-flight slot of a hub when dropped.
struct ClearInflight(Arc<ClaudeStateHub>);

impl Drop for ClearInflight {
    fn drop(&mut self) {
        self.0
            .inflight
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

/// The daemon's background loop: a check at start, then one each time a session start rings
/// [`ClaudeStateHub::trigger`]. Every check is pushed to the clients.
pub async fn run(state: Arc<DaemonState>) {
    let trigger = state.claude_state().trigger();
    loop {
        state.check_claude_state().await;
        trigger.notified().await;
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::*;

    const SIGNED_IN: &str = r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","email":"someone@example.com","orgName":"Acme"}"#;

    /// A stand-in `claude` that prints `stdout`, after `sleep`, exiting `code`.
    fn fake(dir: &Path, stdout: &str, sleep: &str, code: i32) -> Probe {
        let path = dir.join("claude");
        let script = format!("#!/bin/sh\nsleep {sleep}\nprintf '%s' '{stdout}'\nexit {code}\n");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        Probe {
            program: path.into_os_string(),
            env: Vec::new(),
            timeout: Duration::from_secs(5),
            configured: None,
        }
    }

    #[tokio::test]
    async fn claude_state_parse_reads_signed_in_and_out() {
        let dir = tempfile::tempdir().unwrap();
        let r = run_probe(&fake(dir.path(), SIGNED_IN, "0", 0)).await;
        assert_eq!(r.state, ClaudeSignIn::SignedIn);
        assert_eq!(r.method, Some(ClaudeMethod::OwnSignIn));
        assert_eq!(r.reason, None);
        let out = r#"{"loggedIn":false,"authMethod":"none","apiProvider":"firstParty"}"#;
        let r = run_probe(&fake(dir.path(), out, "0", 1)).await;
        assert_eq!(r.state, ClaudeSignIn::SignedOut);
        assert_eq!(r.method, None);
    }

    #[tokio::test]
    async fn claude_state_parse_maps_provider_routes() {
        for (api, method) in [
            ("bedrock", ClaudeMethod::Bedrock),
            ("vertex", ClaudeMethod::Vertex),
            ("foundry", ClaudeMethod::Foundry),
        ] {
            let out =
                format!(r#"{{"loggedIn":true,"authMethod":"third_party","apiProvider":"{api}"}}"#);
            assert_eq!(parse(&out, 1).unwrap().method, Some(method));
        }
    }

    #[tokio::test]
    async fn claude_state_drops_extra_account_fields() {
        let dir = tempfile::tempdir().unwrap();
        let r = run_probe(&fake(dir.path(), SIGNED_IN, "0", 0)).await;
        let wire = serde_json::to_string(&r).unwrap();
        assert!(
            !wire.contains("someone@example.com") && !wire.contains("Acme"),
            "{wire}"
        );
    }

    #[tokio::test]
    async fn claude_state_garbage_output_is_unknown_never_signed_in() {
        let dir = tempfile::tempdir().unwrap();
        for out in ["not json", "{}", r#"{"loggedIn":"yes"}"#] {
            let r = run_probe(&fake(dir.path(), out, "0", 0)).await;
            assert_eq!(r.state, ClaudeSignIn::Unknown, "{out}");
            assert_eq!(r.reason, Some(ClaudeUnknownReason::UnrecognisedOutput));
        }
    }

    #[tokio::test]
    async fn claude_state_timeout_and_missing_binary_are_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let mut slow = fake(dir.path(), SIGNED_IN, "5", 0);
        slow.timeout = Duration::from_millis(200);
        let r = run_probe(&slow).await;
        assert_eq!(
            (r.state, r.reason),
            (ClaudeSignIn::Unknown, Some(ClaudeUnknownReason::TimedOut))
        );
        let missing = Probe {
            program: dir.path().join("absent").into_os_string(),
            ..slow
        };
        let r = run_probe(&missing).await;
        assert_eq!(r.reason, Some(ClaudeUnknownReason::NotInstalled));
    }

    #[tokio::test]
    async fn claude_state_provider_route_not_verifiable_keeps_the_method() {
        let dir = tempfile::tempdir().unwrap();
        let mut probe = fake(dir.path(), "garbage", "0", 0);
        probe.configured = Some(ClaudeMethod::Bedrock);
        let r = run_probe(&probe).await;
        assert_eq!(r.state, ClaudeSignIn::Unknown);
        assert_eq!(r.method, Some(ClaudeMethod::Bedrock));
        assert_eq!(
            r.reason,
            Some(ClaudeUnknownReason::ProviderRouteNotVerifiable)
        );
    }

    #[tokio::test]
    async fn claude_state_check_gets_the_provider_launch_env() {
        let dir = tempfile::tempdir().unwrap();
        let mut probe = fake(dir.path(), "", "0", 0);
        let script = "#!/bin/sh\nprintf '{\"loggedIn\":true,\"authMethod\":\"third_party\",\"apiProvider\":\"%s\"}' \"$PROBE_ROUTE\"\n";
        let path = dir.path().join("claude");
        std::fs::write(&path, script).unwrap();
        probe.env = vec![("PROBE_ROUTE".into(), "vertex".into())];
        let r = run_probe(&probe).await;
        assert_eq!(r.method, Some(ClaudeMethod::Vertex));
    }

    #[tokio::test]
    async fn claude_state_checks_are_single_flight() {
        let dir = tempfile::tempdir().unwrap();
        let counter = dir.path().join("runs");
        let path = dir.path().join("claude");
        let script = format!(
            "#!/bin/sh\necho x >> {}\nsleep 0.4\nprintf '%s' '{SIGNED_IN}'\n",
            counter.display()
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let probe = Probe {
            program: path.into_os_string(),
            env: Vec::new(),
            timeout: Duration::from_secs(5),
            configured: None,
        };
        let hub = Arc::new(ClaudeStateHub::default());
        let (a, b) = tokio::join!(hub.refresh(probe.clone()), hub.refresh(probe));
        assert_eq!(a.0, b.0);
        assert_ne!(a.1, b.1, "exactly one call led");
        assert_eq!(
            std::fs::read_to_string(&counter).unwrap().lines().count(),
            1
        );
        assert_eq!(hub.current(), Some(a.0));
    }

    #[test]
    fn claude_state_an_authentication_failed_start_asks_for_a_check() {
        use micold_core::structured::StructuredEvent;
        let assistant = |error: Option<&str>| StructuredEvent::Assistant {
            message_id: None,
            blocks: Vec::new(),
            parent_tool_use_id: None,
            model: None,
            error: error.map(str::to_owned),
            raw: String::new(),
        };
        assert!(asks_for_check(&assistant(Some("authentication_failed"))));
        assert!(!asks_for_check(&assistant(Some("rate_limit"))));
        assert!(!asks_for_check(&assistant(None)));
    }

    #[tokio::test]
    async fn claude_state_a_ring_does_not_wait_for_a_check_in_flight() {
        let hub = ClaudeStateHub::default();
        // `trigger` is `Notify::notify_one` underneath: it returns at once.
        hub.trigger().notify_one();
        assert!(hub.current().is_none());
    }
}
