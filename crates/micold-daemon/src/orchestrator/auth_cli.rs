//! `micold-daemon orchestrator auth ...` (#1733): offline commands that open the store directly
//! and never talk to a running orchestrator. M1 has `local-link --data-dir D`: it creates a
//! one-time local access link (valid ten minutes, stored only as a hash) and prints the token,
//! alone, on stdout. #1951 calls the same core function at `--serve-web` start.
//!
//! The `auth-test-control` cargo feature adds the e2e hook ([`test_control`]): never built into a
//! release image.

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::sync::Arc;

use micold_core::orchestrator::signin::create_local_link;
use micold_core::orchestrator::{BindScope, TenantId};

use super::authn::unix_now;
use super::config::{self, Defaults as _};
use super::db::{self, SqlAuthStore};

const USAGE: &str =
    "usage: micold-daemon orchestrator auth local-link [--data-dir DIR] [--config FILE]";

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
        _ => Err(invalid(USAGE)),
    }
}

/// Create a local access link in the store `args` name; its token.
fn local_link(args: &[OsString]) -> io::Result<String> {
    let parsed = config::OrchestratorArgs::parse(args)?;
    let env_data_dir = std::env::var_os(config::DATA_DIR_ENV).filter(|v| !v.is_empty());
    let default = super::implicit_config(
        parsed.data_dir.as_deref().map(std::path::Path::as_os_str),
        env_data_dir.as_deref(),
        micold_core::paths::data_dir(),
    );
    let file = super::configured(parsed.config.clone(), default)?;
    let data_dir: PathBuf = match parsed.data_dir.or_else(|| env_data_dir.map(PathBuf::from)) {
        Some(dir) => dir,
        None => match file.data_dir {
            Some(dir) => dir,
            None => config::SystemDefaults.data_dir()?,
        },
    };
    create_link_in(file.database.as_ref(), &data_dir)
}

/// Create a local access link in the store of `database` (SQLite under `data_dir` when none);
/// its token. The store is opened directly, so the orchestrator need not be running.
pub fn create_link_in(
    database: Option<&micold_core::daemon_config::DatabaseConfig>,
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

    use micold_core::orchestrator::{AuthStore, Role, UserId};
    use tokio::io::AsyncWriteExt as _;

    use super::super::authn::{unix_now, AuthEvent, TokenAuthenticator};
    use super::super::http_min;
    use super::*;

    /// The variable that enables the hook.
    pub const ENV: &str = "MICOLD_AUTH_TEST_CONTROL";

    /// Serve the hook on the address `MICOLD_AUTH_TEST_CONTROL` names, if it is set and loopback.
    pub async fn start(
        store: Arc<dyn AuthStore>,
        authenticator: Arc<TokenAuthenticator>,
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
                let (store, authenticator) = (Arc::clone(&store), Arc::clone(&authenticator));
                tokio::spawn(async move {
                    let reply = handle(&mut stream, store, authenticator).await;
                    let _ = stream.write_all(reply.render().as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        })))
    }

    /// `POST /users/<id>/role` with body `owner|operator|viewer`, `POST /users/<id>/remove`.
    async fn handle(
        stream: &mut tokio::net::TcpStream,
        store: Arc<dyn AuthStore>,
        authenticator: Arc<TokenAuthenticator>,
    ) -> http_min::Reply {
        let Ok(Ok(head)) = http_min::read_head(stream).await else {
            return http_min::Reply::error(400, "malformed_request");
        };
        let body = http_min::read_body(stream, &head, 256)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        let path = head.path().to_owned();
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
                _ => Err(micold_core::orchestrator::StoreError::Refused {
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
