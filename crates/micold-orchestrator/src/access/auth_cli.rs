//! `micold-daemon orchestrator auth ...` (#1733): offline commands that open the store directly
//! and never talk to a running orchestrator. M1 has `local-link --data-dir D`: it creates a
//! one-time local access link (valid ten minutes, stored only as a hash) and prints the token,
//! alone, on stdout. #1951 calls the same core function at `--serve-web` start. M2 adds
//! `bootstrap-code`: while no owner exists it replaces an unused bootstrap code by a new one (valid
//! 24 h, stored only as a hash) and prints it alone on stdout; with an owner it refuses. A code
//! already consumed is replaced only by `--reset` (M4, FR-013): it re-arms a live, consumed or
//! expired code while no owner exists, audits `bootstrap_reset`, and refuses with an owner.
//!
//! The `auth-test-control` cargo feature adds the e2e hook ([`test_control`]): never built into a
//! release image.

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::sync::Arc;

use micold_core::access::auth::{AuthStore as _, TokenHash};
use micold_core::access::signin::{bootstrap_code, create_local_link, has_owner};
use micold_core::fleet::record::TenantId;
use micold_core::platform::backend::BindScope;

use super::authn::unix_now;
use crate::access::auth_store::SqlAuthStore;
use crate::platform::config::{self, Defaults as _};
use crate::platform::store as db;

const USAGE: &str = "usage: micold-daemon orchestrator auth local-link|bootstrap-code [--reset] [--data-dir DIR] [--config FILE]";

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_owned())
}

/// `auth <command> ...`: `args` are the arguments after `auth`.
pub fn main(args: &[OsString]) -> io::Result<()> {
    match args.first().and_then(|a| a.to_str()) {
        Some("local-link") => {
            let token = local_link(&args[1..])?;
            let mut out = io::stdout().lock();
            writeln!(out, "{token}")
        }
        Some("bootstrap-code") => {
            let reset = args[1..].iter().any(|arg| arg == "--reset");
            let rest: Vec<OsString> = args[1..]
                .iter()
                .filter(|arg| *arg != "--reset")
                .cloned()
                .collect();
            let (database, data_dir) = store_of(&rest)?;
            let code = if reset {
                reset_bootstrap_in(database.as_ref(), &data_dir)?
            } else {
                bootstrap_code_in(database.as_ref(), &data_dir)?
            };
            let mut out = io::stdout().lock();
            writeln!(out, "{code}")
        }
        _ => Err(invalid(USAGE)),
    }
}

/// Create a local access link in the store `args` name; its token.
fn local_link(args: &[OsString]) -> io::Result<String> {
    let (database, data_dir) = store_of(args)?;
    create_link_in(database.as_ref(), &data_dir)
}

/// The database configuration and data directory `args` name.
fn store_of(
    args: &[OsString],
) -> io::Result<(
    Option<micold_core::platform::daemon_config::DatabaseConfig>,
    PathBuf,
)> {
    let parsed = config::OrchestratorArgs::parse(args)?;
    let env_data_dir = std::env::var_os(config::DATA_DIR_ENV).filter(|v| !v.is_empty());
    let default = crate::platform::runtime::implicit_config(
        parsed.data_dir.as_deref().map(std::path::Path::as_os_str),
        env_data_dir.as_deref(),
        micold_core::platform::paths::data_dir(),
    );
    let file = crate::platform::runtime::configured(parsed.config.clone(), default)?;
    let data_dir: PathBuf = match parsed.data_dir.or_else(|| env_data_dir.map(PathBuf::from)) {
        Some(dir) => dir,
        None => match file.data_dir {
            Some(dir) => dir,
            None => config::SystemDefaults.data_dir()?,
        },
    };
    Ok((file.database, data_dir))
}

/// Replace the unused bootstrap code of the store of `database` by a new one; the code. Refused
/// while an owner exists (FR-013) and once the code was consumed (that is `--reset`, M4).
pub fn bootstrap_code_in(
    database: Option<&micold_core::platform::daemon_config::DatabaseConfig>,
    data_dir: &std::path::Path,
) -> io::Result<String> {
    let handle = db::open(database, BindScope::LoopbackOnly, data_dir)?;
    let store = SqlAuthStore::new(Arc::clone(&handle), TenantId::default());
    if has_owner(&store).map_err(io::Error::other)? {
        return Err(invalid(
            "bootstrap-code: an owner exists, so no bootstrap code is made (FR-013)",
        ));
    }
    let code = bootstrap_code().map_err(io::Error::other)?;
    store
        .set_bootstrap(&TokenHash::hash_of(code.expose()), unix_now())
        .map_err(|e| invalid(&format!("bootstrap-code: {e}")))?;
    Ok(code.expose().clone())
}

/// Re-arm the bootstrap code of the store of `database` with a new one, whatever became of the
/// last (FR-013, `bootstrap-code --reset`); the code. Refused while an owner exists. Audited.
pub fn reset_bootstrap_in(
    database: Option<&micold_core::platform::daemon_config::DatabaseConfig>,
    data_dir: &std::path::Path,
) -> io::Result<String> {
    use micold_core::access::auth::ResetError;
    use micold_core::access::users;
    let handle = db::open(database, BindScope::LoopbackOnly, data_dir)?;
    let store = SqlAuthStore::new(Arc::clone(&handle), TenantId::default());
    let audit =
        crate::access::audit_store::SqlAuditStore::new(Arc::clone(&handle), TenantId::default());
    let code = bootstrap_code().map_err(io::Error::other)?;
    match users::reset_bootstrap(
        &store,
        &audit,
        &TokenHash::hash_of(code.expose()),
        unix_now(),
    ) {
        Ok(()) => Ok(code.expose().clone()),
        Err(ResetError::OwnerExists) => Err(invalid(
            "bootstrap-code --reset: an owner exists, so there is nothing to bootstrap (FR-013)",
        )),
        Err(ResetError::Store(e)) => Err(invalid(&format!("bootstrap-code --reset: {e}"))),
    }
}

/// Create a local access link in the store of `database` (SQLite under `data_dir` when none);
/// its token. The store is opened directly, so the orchestrator need not be running.
pub fn create_link_in(
    database: Option<&micold_core::platform::daemon_config::DatabaseConfig>,
    data_dir: &std::path::Path,
) -> io::Result<String> {
    let handle = db::open(database, BindScope::LoopbackOnly, data_dir)?;
    let store = SqlAuthStore::new(Arc::clone(&handle), TenantId::default());
    let token = create_local_link(&store, unix_now()).map_err(io::Error::other)?;
    Ok(token.expose().clone())
}

/// The e2e hook of `AUTH_TEST_CONTROL` (T016): a loopback HTTP endpoint that changes a user's role
/// or removes a user in the store and publishes the matching [`AuthEvent`], as the owner
/// operations of #1733 M4 will, so an open socket sees it at once. Compiled only with the
/// `auth-test-control` feature and started only when `MICOLD_AUTH_TEST_CONTROL=<loopback addr>`
/// is set; the release image has neither.
#[cfg(feature = "auth-test-control")]
pub mod test_control {
    use std::net::SocketAddr;

    use micold_core::access::audit::AuditStore;
    use micold_core::access::auth::{AuthStore, Provider, Role, UserId};
    use tokio::io::AsyncWriteExt as _;

    use super::super::authn::{unix_now, AuthEvent, TokenAuthenticator};
    use super::*;
    use crate::platform::http_min;

    /// The variable that enables the hook.
    pub const ENV: &str = "MICOLD_AUTH_TEST_CONTROL";

    /// Serve the hook on the address `MICOLD_AUTH_TEST_CONTROL` names, if it is set and loopback.
    pub async fn start(
        store: Arc<dyn AuthStore>,
        audit: Arc<dyn AuditStore>,
        authenticator: Arc<TokenAuthenticator>,
        data_dir: PathBuf,
    ) -> io::Result<Option<tokio::task::JoinHandle<()>>> {
        let Some(text) = std::env::var_os(ENV).filter(|v| !v.is_empty()) else {
            return Ok(None);
        };
        let addr: SocketAddr = text
            .to_str()
            .and_then(|t| t.parse().ok())
            .filter(|a: &SocketAddr| a.ip().is_loopback())
            .ok_or_else(|| invalid("MICOLD_AUTH_TEST_CONTROL must be a loopback address"))?;
        let listener = tokio::net::TcpListener::bind(addr).await?;
        tracing::warn!(%addr, "AUTH_TEST_CONTROL is enabled: test builds only");
        Ok(Some(tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (store, audit, authenticator, data_dir) = (
                    Arc::clone(&store),
                    Arc::clone(&audit),
                    Arc::clone(&authenticator),
                    data_dir.clone(),
                );
                tokio::spawn(async move {
                    let reply = handle(&mut stream, store, audit, authenticator, data_dir).await;
                    let _ = stream.write_all(reply.render().as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        })))
    }

    /// `POST /invites` with body `{"role": "...", "email": "..."?, "ttl_seconds": n?}`: an invite
    /// made by [`micold_core::access::signin::create_invite`], the function the owner
    /// operation of M4 calls (T049); the reply is `{"token": "..."}`, shown once.
    async fn invite(store: Arc<dyn AuthStore>, body: &[u8]) -> http_min::Reply {
        let Ok(request) = serde_json::from_slice::<serde_json::Value>(body) else {
            return http_min::Reply::error(400, "malformed_request");
        };
        let role = request["role"]
            .as_str()
            .map_or(Some(Role::Viewer), Role::parse);
        let Some(role) = role else {
            return http_min::Reply::error(400, "role");
        };
        let email = request["email"].as_str().map(str::to_owned);
        let ttl = request["ttl_seconds"].as_u64().unwrap_or(3600);
        let made = tokio::task::spawn_blocking(move || {
            let by = UserId::new("test-control").expect("a valid id");
            micold_core::access::signin::create_invite(
                store.as_ref(),
                &by,
                role,
                email,
                ttl,
                unix_now(),
            )
        })
        .await;
        match made {
            Ok(Ok(token)) => http_min::Reply::json(
                200,
                serde_json::json!({ "token": token.expose() }).to_string(),
            ),
            _ => http_min::Reply::error(400, "refused"),
        }
    }

    /// What the store and the audit trail hold, for "nothing was stored" checks (#1733 M2):
    /// `GET /users` (`[{"id", "role"}]`), `GET /identities/<provider>/<subject>` (`{"user"}` or
    /// 404) and `GET /audit/<action>` (`{"count"}`).
    async fn read(
        path: &str,
        store: Arc<dyn AuthStore>,
        audit: Arc<dyn AuditStore>,
        data_dir: PathBuf,
    ) -> http_min::Reply {
        let parts: Vec<String> = path
            .trim_matches('/')
            .split('/')
            .map(str::to_owned)
            .collect();
        let answer = tokio::task::spawn_blocking(move || -> Option<serde_json::Value> {
            match parts.iter().map(String::as_str).collect::<Vec<_>>()[..] {
                ["users"] => {
                    let users = store.users().ok()?;
                    Some(serde_json::Value::Array(
                        users
                            .iter()
                            .map(|u| serde_json::json!({"id": u.id.as_str(), "role": u.role.as_str()}))
                            .collect(),
                    ))
                }
                ["identities", provider, subject] => {
                    let user = store
                        .user_by_identity(Provider::parse(provider)?, subject)
                        .ok()??;
                    Some(serde_json::json!({"user": user.id.as_str()}))
                }
                // Every audit row (#1733 M4, SC-007): the secret scan reads them.
                ["audit"] => {
                    let rows = audit.recent(1000, None).ok()?;
                    Some(serde_json::Value::Array(
                        rows.iter()
                            .map(|e| {
                                serde_json::json!({
                                    "action": e.action,
                                    "actor": e.actor,
                                    "target": e.target,
                                    "detail": e.detail,
                                })
                            })
                            .collect(),
                    ))
                }
                // The printable text of the database file and its write-ahead log (SC-007).
                ["dump"] => {
                    let dir = data_dir.join("orchestrator");
                    let mut strings = Vec::new();
                    for name in ["orchestrator.db", "orchestrator.db-wal"] {
                        strings.extend(printable_runs(&std::fs::read(dir.join(name)).ok()?));
                    }
                    Some(serde_json::json!({ "strings": strings }))
                }
                ["audit", action] => {
                    let count = audit
                        .recent(1000, None)
                        .ok()?
                        .iter()
                        .filter(|e| e.action == action)
                        .count();
                    Some(serde_json::json!({"count": count}))
                }
                _ => None,
            }
        })
        .await;
        match answer {
            Ok(Some(value)) => http_min::Reply::json(200, value.to_string()),
            _ => http_min::Reply::error(404, "not_found"),
        }
    }

    /// `POST /users/<id>/role` with body `owner|operator|viewer`, `POST /users/<id>/remove`,
    /// `POST /invites`, and the reads of [`read`] (`GET /audit` and `GET /dump` too).
    /// The runs of at least 8 printable ASCII bytes in `bytes`: what `strings` would show.
    fn printable_runs(bytes: &[u8]) -> Vec<String> {
        let mut runs = Vec::new();
        let mut run = Vec::new();
        for &byte in bytes.iter().chain(std::iter::once(&0)) {
            if byte.is_ascii_graphic() || byte == b' ' {
                run.push(byte);
            } else {
                if run.len() >= 8 {
                    runs.push(String::from_utf8_lossy(&run).into_owned());
                }
                run.clear();
            }
        }
        runs
    }

    async fn handle(
        stream: &mut tokio::net::TcpStream,
        store: Arc<dyn AuthStore>,
        audit: Arc<dyn AuditStore>,
        authenticator: Arc<TokenAuthenticator>,
        data_dir: PathBuf,
    ) -> http_min::Reply {
        let Ok(Ok(head)) = http_min::read_head(stream).await else {
            return http_min::Reply::error(400, "malformed_request");
        };
        let body = http_min::read_body(stream, &head, 1024)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        let path = head.path().to_owned();
        if head.method == "GET" {
            return read(&path, store, audit, data_dir).await;
        }
        if path == "/invites" {
            return invite(store, &body).await;
        }
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        let [users, id, action] = parts[..] else {
            return http_min::Reply::error(404, "not_found");
        };
        let (Ok(user), "users") = (UserId::new(id), users) else {
            return http_min::Reply::error(404, "not_found");
        };
        let done = tokio::task::spawn_blocking({
            let (store, user) = (Arc::clone(&store), user.clone());
            let action = action.to_owned();
            let text = String::from_utf8_lossy(&body).trim().to_owned();
            move || match (action.as_str(), Role::parse(&text)) {
                ("role", Some(role)) => store.set_role(&user, role),
                ("remove", _) => store.remove_user(&user, unix_now()),
                _ => Err(micold_core::fleet::store::StoreError::Refused {
                    reason: "unknown action".to_owned(),
                }),
            }
        })
        .await;
        match done {
            Ok(Ok(())) => {
                authenticator.publish(if action == "remove" {
                    AuthEvent::Removed(user)
                } else {
                    AuthEvent::Changed(user)
                });
                http_min::Reply::json(200, "{}".to_owned())
            }
            _ => http_min::Reply::error(400, "refused"),
        }
    }
}
