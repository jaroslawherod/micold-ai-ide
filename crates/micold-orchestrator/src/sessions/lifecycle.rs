//! The audit of the four lifecycle requests of `/api/ws` (#1738): `create_worktree`,
//! `create_session`, `end_session` and `restart_task`. Each leaves one audit row naming the
//! signed-in user, the action, the target and the outcome (ok, refused, failed), written when the
//! outcome is known. No prompt and no other text a user typed reaches a row (FR-006), and a failed
//! append is logged and changes nothing (FR-007). The role rule itself is
//! [`authz::may_change`](crate::access::authz::may_change) (#1736); this module only records its answer.

use std::sync::Arc;

use micold_core::access::auth::{Role, UserId};
use micold_core::platform::client_api::messages::RequestBody;

use crate::fleet::directory::ApiError;
use crate::trackers::tokens::TokenService;

/// What one lifecycle request asks for. Never holds the `prompt` of a `create_session`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LifecycleCommand {
    CreateWorktree {
        daemon: String,
        project: String,
        branch: String,
    },
    StartSession {
        daemon: String,
        project: String,
        location: String,
    },
    StopSession {
        daemon: String,
        session: String,
    },
    /// `stop_session`: the agent stops and the session is kept (#3001). [`Self::StopSession`] is
    /// `end_session`, which removes it; the log tells the two apart.
    HaltSession {
        daemon: String,
        session: String,
    },
    RestartTask {
        daemon: String,
        task: String,
    },
}

/// The longest a value of a target or a reason may be in a row.
const MAX_VALUE: usize = 128;

/// `value` as one `key=value` token: whitespace, `=` and control characters become `_` and the
/// length is capped, so what a client typed cannot forge another field or push the row over the
/// store's limit.
fn token(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_whitespace() || c == '=' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .take(MAX_VALUE)
        .collect()
}

impl LifecycleCommand {
    /// The lifecycle command `body` is, `None` for every other request.
    pub(crate) fn of(body: &RequestBody) -> Option<Self> {
        Some(match body {
            RequestBody::CreateWorktree {
                daemon,
                project,
                branch,
                from: _,
            } => Self::CreateWorktree {
                daemon: daemon.clone(),
                project: project.clone(),
                branch: branch.clone(),
            },
            RequestBody::CreateSession {
                daemon,
                project,
                location,
                kind: _,
                structured: _,
                prompt: _,
                permission_mode: _,
                model: _,
            } => Self::StartSession {
                daemon: daemon.clone(),
                project: project.clone(),
                location: location.clone(),
            },
            RequestBody::EndSession { daemon, session } => Self::StopSession {
                daemon: daemon.clone(),
                session: session.clone(),
            },
            RequestBody::StopSession { daemon, session } => Self::HaltSession {
                daemon: daemon.clone(),
                session: session.clone(),
            },
            RequestBody::RestartTask { daemon, task } => Self::RestartTask {
                daemon: daemon.clone(),
                task: task.clone(),
            },
            _ => return None,
        })
    }

    /// The audit action.
    pub(crate) fn action(&self) -> &'static str {
        match self {
            Self::CreateWorktree { .. } => "worktree.create",
            Self::StartSession { .. } => "session.start",
            Self::StopSession { .. } => "session.stop",
            Self::HaltSession { .. } => "session.halt",
            Self::RestartTask { .. } => "task.restart",
        }
    }

    /// The audit target, `key=value` pairs; `started` is the new session's id, given only for a
    /// start that succeeded.
    pub(crate) fn target(&self, started: Option<&str>) -> String {
        match self {
            Self::CreateWorktree {
                daemon,
                project,
                branch,
            } => format!(
                "daemon={} project={} branch={}",
                token(daemon),
                token(project),
                token(branch)
            ),
            Self::StartSession {
                daemon,
                project,
                location,
            } => {
                let mut target = format!(
                    "daemon={} project={} location={}",
                    token(daemon),
                    token(project),
                    token(location)
                );
                if let Some(session) = started {
                    target.push_str(" session=");
                    target.push_str(&token(session));
                }
                target
            }
            Self::StopSession { daemon, session } | Self::HaltSession { daemon, session } => {
                format!("daemon={} session={}", token(daemon), token(session))
            }
            Self::RestartTask { daemon, task } => {
                format!("daemon={} task={}", token(daemon), token(task))
            }
        }
    }
}

/// What stopped a command before the directory ran it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The role may not change sessions (#1736).
    Role,
    /// The daemon is not one the connection may drive.
    Visibility,
    /// The connection already has its limit of worktree creations in flight.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the worktree create audit lands in M2 of #1738")
    )]
    Busy,
}

/// How a lifecycle request ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    Ok,
    Refused {
        by: Refusal,
    },
    /// The directory or the relay failed it, or the daemon list did; `reason` is an
    /// orchestrator token, never user input.
    Failed {
        reason: String,
    },
}

impl Outcome {
    /// The outcome of a directory call: its refusal kind, else its error code's name; never the
    /// message.
    pub(crate) fn of<T>(result: &Result<T, ApiError>) -> Self {
        match result {
            Ok(_) => Self::Ok,
            Err(error) => Self::Failed {
                reason: error.reason.clone().unwrap_or_else(|| {
                    serde_json::to_value(error.code)
                        .ok()
                        .and_then(|name| name.as_str().map(str::to_owned))
                        .unwrap_or_else(|| "internal".to_owned())
                }),
            },
        }
    }

    /// The audit detail.
    pub(crate) fn detail(&self) -> String {
        match self {
            Self::Ok => "outcome=ok".to_owned(),
            Self::Refused { by } => {
                let (by, reason) = match by {
                    Refusal::Role => ("role", "forbidden"),
                    Refusal::Visibility => ("visibility", "not_permitted"),
                    Refusal::Busy => ("busy", "busy"),
                };
                format!("outcome=refused by={by} reason={reason}")
            }
            Self::Failed { reason } => format!("outcome=failed reason={}", token(reason)),
        }
    }
}

/// Who the audit names: the signed-in user, else the connection's role (FR-008).
pub(crate) fn actor(user: Option<&UserId>, role: Role) -> String {
    match user {
        Some(user) => format!("user:{user}"),
        None => format!("client:{}", role.as_str()),
    }
}

/// The writer of one connection's lifecycle rows.
#[derive(Clone)]
pub(crate) struct LifecycleAudit {
    pub(crate) tokens: Arc<TokenService>,
    pub(crate) actor: String,
}

impl LifecycleAudit {
    /// Append one row for `cmd` and wait for it. The append blocks, so it runs off the runtime's
    /// thread; a failure is logged by the store and changes nothing (FR-007).
    pub(crate) async fn write(
        &self,
        cmd: &LifecycleCommand,
        started: Option<&str>,
        outcome: Outcome,
    ) {
        let tokens = Arc::clone(&self.tokens);
        let actor = self.actor.clone();
        let action = cmd.action();
        let target = cmd.target(started);
        let detail = outcome.detail();
        let done =
            tokio::task::spawn_blocking(move || tokens.audit(&actor, action, &target, &detail))
                .await;
        if done.is_err() {
            tracing::warn!(action, "lifecycle audit row not written");
        }
    }
}

/// Write the row of `lifecycle` (a lifecycle request and its writer) when the request is one and
/// the orchestrator keeps an audit trail; otherwise nothing.
pub(crate) async fn record(
    lifecycle: &Option<(LifecycleCommand, LifecycleAudit)>,
    started: Option<&str>,
    outcome: Outcome,
) {
    if let Some((cmd, audit)) = lifecycle {
        audit.write(cmd, started, outcome).await;
    }
}

#[cfg(test)]
mod tests {
    use micold_core::access::audit::AuditStore;
    use micold_core::fleet::record::TenantId;
    use serde_json::json;

    use super::*;
    use crate::access::audit_store::SqlAuditStore;
    use crate::platform::runtime::Clock;
    use crate::platform::store::StoreHandle;

    const PROMPT: &str = "SECRET-PROMPT-TEXT";

    fn body(value: serde_json::Value) -> RequestBody {
        serde_json::from_value(value).expect("a request")
    }

    fn create_session() -> RequestBody {
        body(
            json!({"type":"create_session","daemon":"d1","project":"p","location":"l",
            "kind":"terminal","prompt":PROMPT}),
        )
    }

    fn create_worktree() -> RequestBody {
        body(
            json!({"type":"create_worktree","daemon":"d1","project":"p","branch":"b",
            "from":"new"}),
        )
    }

    #[test]
    fn a_lifecycle_request_is_recognised_and_every_other_is_not() {
        let cases = [
            (
                create_worktree(),
                LifecycleCommand::CreateWorktree {
                    daemon: "d1".into(),
                    project: "p".into(),
                    branch: "b".into(),
                },
                "worktree.create",
            ),
            (
                create_session(),
                LifecycleCommand::StartSession {
                    daemon: "d1".into(),
                    project: "p".into(),
                    location: "l".into(),
                },
                "session.start",
            ),
            (
                body(json!({"type":"end_session","daemon":"d1","session":"s"})),
                LifecycleCommand::StopSession {
                    daemon: "d1".into(),
                    session: "s".into(),
                },
                "session.stop",
            ),
            (
                body(json!({"type":"stop_session","daemon":"d1","session":"s"})),
                LifecycleCommand::HaltSession {
                    daemon: "d1".into(),
                    session: "s".into(),
                },
                "session.halt",
            ),
            (
                body(json!({"type":"restart_task","daemon":"d1","task":"t"})),
                LifecycleCommand::RestartTask {
                    daemon: "d1".into(),
                    task: "t".into(),
                },
                "task.restart",
            ),
        ];
        for (request, command, action) in cases {
            let found = LifecycleCommand::of(&request).expect("a lifecycle command");
            assert_eq!(found, command);
            assert_eq!(found.action(), action);
        }
        for other in [
            json!({"type":"send_prompt","daemon":"d1","session":"s","text":"hi"}),
            json!({"type":"list_daemons"}),
            json!({"type":"delete_project","project":"p"}),
        ] {
            assert_eq!(LifecycleCommand::of(&body(other)), None);
        }
    }

    #[test]
    fn the_target_names_what_the_request_acted_on() {
        let start = LifecycleCommand::of(&create_session()).unwrap();
        assert_eq!(start.target(None), "daemon=d1 project=p location=l");
        assert_eq!(
            start.target(Some("s-42")),
            "daemon=d1 project=p location=l session=s-42"
        );
        assert_eq!(
            LifecycleCommand::of(&create_worktree())
                .unwrap()
                .target(None),
            "daemon=d1 project=p branch=b"
        );
        let stop = LifecycleCommand::StopSession {
            daemon: "d1".into(),
            session: "s".into(),
        };
        assert_eq!(stop.target(None), "daemon=d1 session=s");
        let restart = LifecycleCommand::RestartTask {
            daemon: "d1".into(),
            task: "t".into(),
        };
        assert_eq!(restart.target(None), "daemon=d1 task=t");
    }

    #[test]
    fn the_detail_names_the_outcome_and_its_reason() {
        assert_eq!(Outcome::Ok.detail(), "outcome=ok");
        for (by, text) in [
            (Refusal::Role, "outcome=refused by=role reason=forbidden"),
            (
                Refusal::Visibility,
                "outcome=refused by=visibility reason=not_permitted",
            ),
            (Refusal::Busy, "outcome=refused by=busy reason=busy"),
        ] {
            assert_eq!(Outcome::Refused { by }.detail(), text);
        }
        assert_eq!(
            Outcome::Failed {
                reason: "internal".into()
            }
            .detail(),
            "outcome=failed reason=internal"
        );
    }

    #[test]
    fn a_failed_call_gives_its_refusal_kind_else_its_code_never_its_message() {
        use micold_core::platform::client_api::messages::ErrorCode;
        let refused: Result<(), _> = Err(ApiError::refused("unknown_provider", PROMPT));
        assert_eq!(
            Outcome::of(&refused),
            Outcome::Failed {
                reason: "unknown_provider".into()
            }
        );
        let typed: Result<(), _> = Err(ApiError::new(ErrorCode::NotFound, PROMPT));
        assert_eq!(
            Outcome::of(&typed),
            Outcome::Failed {
                reason: "not_found".into()
            }
        );
        assert_eq!(Outcome::of(&Ok::<_, ApiError>(())), Outcome::Ok);
    }

    #[test]
    fn no_target_or_detail_holds_the_prompt() {
        let start = LifecycleCommand::of(&create_session()).unwrap();
        let text = format!(
            "{} {} {}",
            start.target(Some("s")),
            Outcome::Ok.detail(),
            Outcome::of(&Err::<(), _>(ApiError::refused("x", PROMPT))).detail()
        );
        assert!(!text.contains(PROMPT), "{text}");
    }

    #[test]
    fn a_typed_value_cannot_forge_a_field_or_overflow_the_row() {
        let stop = LifecycleCommand::StopSession {
            daemon: "d1 outcome=ok".into(),
            session: "s\nsession=x".into(),
        };
        assert_eq!(
            stop.target(None),
            "daemon=d1_outcome_ok session=s_session_x"
        );
        let long = Outcome::Failed {
            reason: "x".repeat(10_000),
        };
        assert!(long.detail().len() < 200, "{}", long.detail().len());
    }

    #[test]
    fn the_actor_is_the_user_else_the_role() {
        let user = UserId::new("u-1").unwrap();
        assert_eq!(actor(Some(&user), Role::Operator), "user:u-1");
        assert_eq!(actor(None, Role::Viewer), "client:viewer");
    }

    struct Wall;

    impl Clock for Wall {
        fn now(&self) -> std::time::Instant {
            std::time::Instant::now()
        }

        fn wall_secs(&self) -> u64 {
            1_700_000_000
        }
    }

    #[test]
    fn write_appends_exactly_one_row_from_inside_a_runtime() {
        let tmp = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        let tokens =
            Arc::new(TokenService::open(Arc::clone(&db), tmp.path(), Arc::new(Wall)).unwrap());
        let audit = LifecycleAudit {
            tokens,
            actor: "user:u-1".into(),
        };
        let start = LifecycleCommand::of(&create_session()).unwrap();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(audit.write(&start, Some("s-42"), Outcome::Ok));
        let rows = SqlAuditStore::new(db, TenantId::default())
            .recent(50, None)
            .unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].actor, "user:u-1");
        assert_eq!(rows[0].action, "session.start");
        assert_eq!(
            rows[0].target,
            "daemon=d1 project=p location=l session=s-42"
        );
        assert_eq!(rows[0].detail, "outcome=ok");
    }
}
